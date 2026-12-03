//! `lh memory list|show|add|edit|forget|erase|pin|private|review|reindex|privatize-people` through the daemon
//! (specs: memory-facts "Memory API and CLI", memory-review "Review queue", memory-retrieval
//! "Index maintenance and performance").

use std::io::{BufRead, Write};
use std::process::ExitCode;

use lh_client::{Daemon, Error as Failure};
use lh_proto::{
    AcceptCandidate, CandidateList, CandidateRejected, EditFact, EraseFact, FactErased, FactList,
    FactSource, MemoryCandidate, MemoryFact, NewFactRequest, PeopleFactsPrivatized, Reindexed,
    SetPinned, SetPrivate,
};

use crate::chat::report;

/// Filters of `lh memory list`.
pub struct ListArgs {
    pub kind: Option<String>,
    pub text: Option<String>,
    pub history: bool,
    pub as_of: Option<String>,
    pub entity: Option<String>,
    pub json: bool,
}

fn run(d: &Daemon, r: Result<(), Failure>) -> ExitCode {
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(f) => report(f, d.base()),
    }
}

/// `/v1/memory/facts` with the list filters as a query string.
pub fn list_path(a: &ListArgs) -> String {
    let mut url = reqwest::Url::parse("http://daemon/v1/memory/facts").expect("static url");
    {
        let mut q = url.query_pairs_mut();
        if let Some(k) = &a.kind {
            q.append_pair("kind", k);
        }
        if let Some(t) = &a.text {
            q.append_pair("text", t);
        }
        if a.history {
            q.append_pair("history", "true");
        }
        if let Some(t) = &a.as_of {
            q.append_pair("as_of", t);
        }
        if let Some(e) = &a.entity {
            q.append_pair("entity", e);
        }
    }
    match url.query() {
        Some(q) if !q.is_empty() => format!("{}?{q}", url.path()),
        _ => url.path().to_string(),
    }
}

/// One line per fact: id, kind, text, flags, and the validity period of past versions.
pub fn fact_line(f: &MemoryFact) -> String {
    let mut s = format!("{}  {:<10}  {}", f.id, f.kind, f.text);
    if f.pinned {
        s.push_str("  [pinned]");
    }
    if f.private {
        s.push_str("  [private]");
    }
    if let Some(to) = &f.valid_to {
        s.push_str(&format!("  (valid {} – {})", f.valid_from, to));
    }
    s
}

fn source_text(s: &FactSource) -> String {
    s.label()
}

fn print_facts(facts: &[MemoryFact], json: bool) {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&FactList {
                facts: facts.to_vec()
            })
            .expect("json")
        );
    } else if facts.is_empty() {
        println!("no facts; add one with: lh memory add \"<text>\"");
    } else {
        for f in facts {
            println!("{}", fact_line(f));
        }
    }
}

pub async fn list(base: &str, a: ListArgs) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let l: FactList = d.get(&list_path(&a)).await?;
        print_facts(&l.facts, a.json);
        Ok(())
    }
    .await;
    run(&d, r)
}

pub async fn show(base: &str, id: &str, json: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let f: MemoryFact = d.get(&format!("/v1/memory/facts/{id}")).await?;
        let h: FactList = d.get(&format!("/v1/memory/facts/{id}/history")).await?;
        if json {
            print_facts(&h.facts, true);
            return Ok(());
        }
        println!("{}", fact_line(&f));
        println!(
            "kind: {}; confidence: {}; source: {}",
            f.kind,
            f.confidence,
            source_text(&f.source)
        );
        if !f.entities.is_empty() {
            println!("about: {}", f.entities.join(", "));
        }
        let mut flags = Vec::new();
        if f.pinned {
            flags.push("pinned");
        }
        if f.private {
            flags.push("private");
        }
        println!(
            "flags: {}",
            if flags.is_empty() {
                "none".to_string()
            } else {
                flags.join(", ")
            }
        );
        match &f.valid_to {
            None => println!(
                "valid from {} (current); recorded {}",
                f.valid_from, f.recorded_at
            ),
            Some(to) => println!(
                "valid from {} to {} (no longer current); recorded {}",
                f.valid_from, to, f.recorded_at
            ),
        }
        println!("history (oldest first):");
        for v in &h.facts {
            let to = v.valid_to.as_deref().unwrap_or("now");
            let mark = if v.id == f.id { "*" } else { " " };
            println!("{mark} {} – {}  {}  ({})", v.valid_from, to, v.text, v.id);
        }
        Ok(())
    }
    .await;
    run(&d, r)
}

pub async fn add(
    base: &str,
    text: &str,
    kind: Option<String>,
    entities: Vec<String>,
    private: bool,
    pinned: bool,
) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let f: MemoryFact = d
            .post(
                "/v1/memory/facts",
                &NewFactRequest {
                    text: text.to_string(),
                    kind,
                    entities,
                    private,
                    pinned,
                    scope: None,
                },
            )
            .await?;
        println!("remembered: {}", fact_line(&f));
        Ok(())
    }
    .await;
    run(&d, r)
}

pub async fn edit(base: &str, id: &str, text: &str) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let f: MemoryFact = d
            .patch(
                &format!("/v1/memory/facts/{id}"),
                &EditFact {
                    text: Some(text.to_string()),
                    ..EditFact::default()
                },
            )
            .await?;
        println!("new version: {}", fact_line(&f));
        Ok(())
    }
    .await;
    run(&d, r)
}

pub async fn reindex(base: &str) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let n: Reindexed = d.post("/v1/memory/reindex", &serde_json::json!({})).await?;
        println!("search index rebuilt: {} facts", n.facts);
        Ok(())
    }
    .await;
    run(&d, r)
}

/// `lh memory privatize-people [--apply]` (change fix-acceptance-2026-12-03).
pub async fn privatize_people(base: &str, apply: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let out: PeopleFactsPrivatized = d
            .post(
                "/v1/memory/privatize-people",
                &serde_json::json!({ "apply": apply }),
            )
            .await?;
        if out.facts.is_empty() {
            println!("no facts about other people in project memory that are not private");
            return Ok(());
        }
        for f in &out.facts {
            println!("{}  [{}]", fact_line(f), f.scope);
        }
        if out.applied {
            println!(
                "{} facts marked private; project memory files are rewritten without them (older git commits of the project still have them)",
                out.facts.len()
            );
        } else {
            println!(
                "{} facts would be marked private (dry run); run again with --apply",
                out.facts.len()
            );
        }
        Ok(())
    }
    .await;
    run(&d, r)
}

pub async fn forget(base: &str, id: &str) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let f: MemoryFact = d
            .post(
                &format!("/v1/memory/facts/{id}/forget"),
                &serde_json::json!({}),
            )
            .await?;
        println!("forgotten (history kept): {}", fact_line(&f));
        Ok(())
    }
    .await;
    run(&d, r)
}

pub(crate) fn read_line(prompt: &str) -> Option<String> {
    eprint!("{prompt}");
    let _ = std::io::stderr().flush();
    let mut s = String::new();
    match std::io::stdin().lock().read_line(&mut s) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(s.trim().to_string()),
    }
}

/// Erase asks for `yes` on stdin unless `--yes` is given.
pub async fn erase(base: &str, id: &str, yes: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    if !yes {
        let f: MemoryFact = match d.get(&format!("/v1/memory/facts/{id}")).await {
            Ok(f) => f,
            Err(e) => return report(e, d.base()),
        };
        eprintln!("{}", fact_line(&f));
        let answer = read_line(
            "Erase this fact and its whole history for good? This cannot be undone. Type yes to confirm: ",
        );
        if !matches!(answer.as_deref(), Some("yes" | "y")) {
            eprintln!("not erased");
            return ExitCode::from(1);
        }
    }
    let r = async {
        let e: FactErased = d
            .post(
                &format!("/v1/memory/facts/{id}/erase"),
                &EraseFact { confirm: true },
            )
            .await?;
        println!("erased: {}", e.erased);
        Ok(())
    }
    .await;
    run(&d, r)
}

pub async fn pin(base: &str, id: &str, on: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let f: MemoryFact = d
            .post(
                &format!("/v1/memory/facts/{id}/pin"),
                &SetPinned { pinned: on },
            )
            .await?;
        println!("{}", fact_line(&f));
        Ok(())
    }
    .await;
    run(&d, r)
}

pub async fn private(base: &str, id: &str, on: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let f: MemoryFact = d
            .post(
                &format!("/v1/memory/facts/{id}/private"),
                &SetPrivate { private: on },
            )
            .await?;
        println!("{}", fact_line(&f));
        Ok(())
    }
    .await;
    run(&d, r)
}

fn candidate_text(i: usize, n: usize, c: &MemoryCandidate) -> String {
    let mut s = format!("[{i}/{n}] {}  ({}", c.text, c.kind);
    if c.private {
        s.push_str(", private");
    }
    s.push(')');
    if let Some(r) = &c.replaces {
        s.push_str(&format!(
            "\n      replaces: {}",
            c.replaces_text.as_deref().unwrap_or(r)
        ));
    }
    s.push_str(&format!("\n      from {}", source_text(&c.source)));
    s
}

/// Walk the review queue: accept, edit then accept, reject, skip, or quit; answers come from
/// stdin, one line each.
pub async fn review(base: &str) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let l: CandidateList = d.get("/v1/memory/candidates").await?;
        if l.candidates.is_empty() {
            println!("nothing to review");
            return Ok(());
        }
        let n = l.candidates.len();
        let (mut accepted, mut rejected) = (0, 0);
        for (i, c) in l.candidates.iter().enumerate() {
            println!("{}", candidate_text(i + 1, n, c));
            let text = loop {
                let Some(a) = read_line("  [a]ccept  [e]dit  [r]eject  [s]kip  [q]uit > ") else {
                    break None;
                };
                match a.as_str() {
                    "a" | "accept" => break Some(None),
                    "e" | "edit" => match read_line("  new text > ") {
                        Some(t) if !t.is_empty() => break Some(Some(t)),
                        _ => continue,
                    },
                    "r" | "reject" => {
                        let _: CandidateRejected = d
                            .post(
                                &format!("/v1/memory/candidates/{}/reject", c.id),
                                &serde_json::json!({}),
                            )
                            .await?;
                        rejected += 1;
                        println!("  rejected");
                        break Some(Some(String::new()));
                    }
                    "s" | "skip" | "" => break Some(Some(String::new())),
                    "q" | "quit" => break None,
                    _ => continue,
                }
            };
            match text {
                None => break,
                Some(Some(t)) if t.is_empty() => {} // rejected or skipped
                Some(t) => {
                    let f: MemoryFact = d
                        .post(
                            &format!("/v1/memory/candidates/{}/accept", c.id),
                            &AcceptCandidate { text: t },
                        )
                        .await?;
                    accepted += 1;
                    println!("  remembered: {}", fact_line(&f));
                }
            }
        }
        println!("accepted {accepted}, rejected {rejected}");
        Ok(())
    }
    .await;
    run(&d, r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_path_encodes_filters() {
        let a = ListArgs {
            kind: Some("rule".into()),
            text: Some("отчёт по ГОСТ".into()),
            history: true,
            as_of: Some("2026-12-01T10:00:00+03:00".into()),
            entity: None,
            json: false,
        };
        let p = list_path(&a);
        assert!(p.starts_with("/v1/memory/facts?kind=rule&text=%D0"), "{p}");
        assert!(p.contains("history=true"), "{p}");
        assert!(p.contains("as_of=2026-12-01T10%3A00%3A00%2B03%3A00"), "{p}");
        let none = ListArgs {
            kind: None,
            text: None,
            history: false,
            as_of: None,
            entity: None,
            json: true,
        };
        assert_eq!(list_path(&none), "/v1/memory/facts");
    }
}
