//! The memory block of a model call (spec: memory-retrieval, "Context for each model call";
//! design §4, §5): pinned facts first, then ranked ones, until the token budget is reached.
//! Each line carries the fact id. Privacy filtering is the caller's job (it knows the model).

use crate::Fact;

/// Default `memory.context_tokens`.
pub const DEFAULT_BUDGET: usize = 1500;

/// First line of the block.
pub const HEADER: &str = "Memory (facts about the user; cite as [fact:<id>] when used):";

/// Rough token count without a tokenizer: Cyrillic characters at 3.2 per token, everything
/// else at 4 per token, rounded up.
pub fn estimate_tokens(s: &str) -> usize {
    let (mut cyr, mut other) = (0usize, 0usize);
    for c in s.chars() {
        if ('\u{0400}'..='\u{04FF}').contains(&c) {
            cyr += 1;
        } else {
            other += 1;
        }
    }
    (cyr as f64 / 3.2 + other as f64 / 4.0).ceil() as usize
}

/// One line of the block.
pub fn line(f: &Fact) -> String {
    format!("- [fact:{}] {}", f.id, f.text.replace('\n', " "))
}

/// A built block and the ids it contains, in block order.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub text: String,
    pub fact_ids: Vec<String>,
}

/// Build the block from `pinned` then `ranked` (duplicates skipped) within `budget` tokens
/// (header included). A fact whose line does not fit is skipped and shorter ones after it may
/// still fit. `None` when no fact fits.
pub fn build(pinned: &[Fact], ranked: &[Fact], budget: usize) -> Option<Block> {
    let mut text = HEADER.to_string();
    let mut used = estimate_tokens(HEADER);
    let mut ids: Vec<String> = Vec::new();
    for f in pinned.iter().chain(ranked) {
        if ids.contains(&f.id) {
            continue;
        }
        let l = line(f);
        // +1 for the newline
        let cost = estimate_tokens(&l) + 1;
        if used + cost > budget {
            continue;
        }
        used += cost;
        text.push('\n');
        text.push_str(&l);
        ids.push(f.id.clone());
    }
    (!ids.is_empty()).then_some(Block {
        text,
        fact_ids: ids,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Kind, NewFact, new_id};

    fn fact(text: &str, pinned: bool) -> Fact {
        let mut f = NewFact::manual(text, Kind::Fact).into_fact(new_id(), "2026-01-01T00:00:00Z");
        f.pinned = pinned;
        f
    }

    #[test]
    fn budget_respected() {
        let pinned = vec![fact("Отвечать по-русски", true), fact("Зовут Игорь", true)];
        let ranked: Vec<Fact> = (0..500)
            .map(|i| fact(&format!("Отчёт номер {i} оформлен по ГОСТ 7.32"), false))
            .collect();
        let b = build(&pinned, &ranked, 1500).unwrap();
        assert!(
            estimate_tokens(&b.text) <= 1500,
            "{}",
            estimate_tokens(&b.text)
        );
        assert!(
            b.fact_ids
                .starts_with(&[pinned[0].id.clone(), pinned[1].id.clone()])
        );
        assert!(b.fact_ids.len() > 10 && b.fact_ids.len() < 502);
        assert!(
            b.text
                .contains(&format!("[fact:{}] Отвечать по-русски", pinned[0].id))
        );
    }

    #[test]
    fn estimate_is_script_aware() {
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("абвгдежзий"), 4);
        assert_eq!(estimate_tokens(""), 0);
    }

    #[test]
    fn nothing_fits_is_none() {
        assert!(build(&[], &[], 1500).is_none());
        assert!(build(&[fact("x", true)], &[], 5).is_none());
    }
}
