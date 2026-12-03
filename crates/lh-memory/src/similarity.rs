//! Text similarity without embeddings (design §4): normalize (lowercase, ё → е, punctuation
//! removed), drop stop words (negations are kept), stem (Snowball RU/EN, chosen per token by
//! script), then score = max(soft token-set Jaccard, character-trigram Dice).
//!
//! Soft Jaccard counts two stems as the same token when they are equal or share a prefix of at
//! least 2 characters that covers all but one character of the shorter stem, so person forms
//! of one verb match ("пью" / "пьет", "живу" / "живет").

use std::collections::HashSet;

use rust_stemmers::{Algorithm, Stemmer};

/// At or above: the same fact (the candidate is dropped).
pub const DUPLICATE: f64 = 0.8;
/// From this up to [`DUPLICATE`]: related enough to be a conflicting version.
pub const CONFLICT_MIN: f64 = 0.3;

const STOP_RU: &[&str] = &[
    "в",
    "во",
    "на",
    "и",
    "а",
    "о",
    "об",
    "обо",
    "с",
    "со",
    "к",
    "ко",
    "у",
    "по",
    "за",
    "из",
    "от",
    "до",
    "для",
    "что",
    "это",
    "как",
    "же",
    "ли",
    "бы",
    "я",
    "мне",
    "меня",
    "мной",
    "мой",
    "моя",
    "мое",
    "мои",
    "он",
    "она",
    "оно",
    "они",
    "его",
    "ее",
    "их",
    "ты",
    "вы",
    "мы",
    "то",
    "так",
    "уже",
    "очень",
    "есть",
    "был",
    "была",
    "было",
    "были",
    "пользователь",
    "пользователя",
    "пользователю",
];
const STOP_EN: &[&str] = &[
    "the", "a", "an", "i", "my", "me", "is", "am", "are", "was", "to", "of", "in", "on", "and",
    "at", "for", "with", "he", "she", "they", "his", "her", "their", "that", "this", "it", "be",
    "user", "user's",
];

fn is_cyrillic(s: &str) -> bool {
    s.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
}

/// Lowercase, ё → е, every non-alphanumeric character becomes a space.
pub fn normalize(s: &str) -> String {
    crate::fold(s)
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect()
}

/// Stems of the content words, in order.
pub fn stems(s: &str) -> Vec<String> {
    let ru = Stemmer::create(Algorithm::Russian);
    let en = Stemmer::create(Algorithm::English);
    normalize(s)
        .split_whitespace()
        .filter(|w| !STOP_RU.contains(w) && !STOP_EN.contains(w))
        .map(|w| {
            if is_cyrillic(w) {
                ru.stem(w).into_owned()
            } else {
                en.stem(w).into_owned()
            }
        })
        .collect()
}

/// Two stems count as one token when equal or when they differ only in the ending (see the
/// module docs).
pub fn same_token(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let (la, lb) = (a.chars().count(), b.chars().count());
    let cp = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
    cp >= 2 && cp + 1 >= la.min(lb)
}

/// Token-set Jaccard where near-equal stems count as one token.
pub fn soft_jaccard(a: &[String], b: &[String]) -> f64 {
    let a: Vec<&String> = a.iter().collect::<HashSet<_>>().into_iter().collect();
    let b: Vec<&String> = b.iter().collect::<HashSet<_>>().into_iter().collect();
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let mut used = vec![false; b.len()];
    let mut matched = 0usize;
    for x in &a {
        if let Some(i) = (0..b.len()).find(|&i| !used[i] && same_token(x, b[i])) {
            used[i] = true;
            matched += 1;
        }
    }
    matched as f64 / (a.len() + b.len() - matched) as f64
}

fn trigrams(s: &str) -> HashSet<[char; 3]> {
    let chars: Vec<char> = format!("  {s} ").chars().collect();
    chars.windows(3).map(|w| [w[0], w[1], w[2]]).collect()
}

/// Dice coefficient of character trigrams.
pub fn trigram_dice(a: &str, b: &str) -> f64 {
    let (x, y) = (trigrams(a), trigrams(b));
    if x.is_empty() && y.is_empty() {
        return 1.0;
    }
    2.0 * x.intersection(&y).count() as f64 / (x.len() + y.len()) as f64
}

/// Similarity of two fact texts in 0..=1.
pub fn similarity(a: &str, b: &str) -> f64 {
    let (sa, sb) = (stems(a), stems(b));
    soft_jaccard(&sa, &sb).max(trigram_dice(&sa.join(" "), &sb.join(" ")))
}

/// Whether `text` mentions `entity` (every stem of the entity matches a stem of the text, so
/// inflected forms count: "Москва" is mentioned in "живу в Москве").
pub fn mentions(text: &str, entity: &str) -> bool {
    let t = stems(text);
    let e = stems(entity);
    !e.is_empty() && e.iter().all(|x| t.iter().any(|y| same_token(x, y)))
}

/// Negation words; a fact and its negation are never the same fact.
const NEGATIONS: &[&str] = &[
    "не",
    "нет",
    "ни",
    "никогда",
    "not",
    "no",
    "never",
    "don",
    "doesn",
];

/// Whether the text says "not" (an odd number of negation words).
fn negated(s: &str) -> bool {
    normalize(s)
        .split_whitespace()
        .filter(|w| NEGATIONS.contains(w))
        .count()
        % 2
        == 1
}

/// The same fact: similar enough ([`DUPLICATE`]) and both or neither negated («Пишу отчёты
/// по ГОСТ» and «Не пишу отчёты по ГОСТ» are not; change fix-acceptance-2026-12-03).
pub fn is_duplicate(a: &str, b: &str) -> bool {
    negated(a) == negated(b) && similarity(a, b) >= DUPLICATE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicates_across_person_forms() {
        let s = similarity("Не пьёт кофе", "Не пью кофе");
        assert!(s >= DUPLICATE, "{s}");
        assert!(is_duplicate("Живёт в Казани", "Я живу в Казани"));
        assert!(is_duplicate("Prefers dark mode", "prefers the dark mode"));
    }

    #[test]
    fn negation_is_not_a_duplicate() {
        let s = similarity("Не пьёт кофе", "Пьёт кофе");
        assert!(s < DUPLICATE, "{s}");
        assert!(!is_duplicate(
            "Пишу отчёты по ГОСТ",
            "Не пишу отчёты по ГОСТ"
        ));
        assert!(!is_duplicate("Doesn't drink coffee", "Drinks coffee"));
        assert!(is_duplicate("Пишу отчёты по ГОСТ", "Пишет отчёты по ГОСТ"));
    }

    #[test]
    fn conflicting_versions_are_related() {
        let s = similarity("Живёт в Москве", "Живёт в Казани");
        assert!((CONFLICT_MIN..DUPLICATE).contains(&s), "{s}");
    }

    #[test]
    fn inflected_mentions() {
        assert!(mentions("Я живу в Москве", "Москва"));
        assert!(!mentions("Я живу в Казани", "Москва"));
    }

    #[test]
    fn unrelated_facts_score_low() {
        let s = similarity("Пишу отчёты по ГОСТ", "Любит зелёный чай");
        assert!(s < CONFLICT_MIN, "{s}");
    }
}
