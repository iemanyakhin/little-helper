//! `lh inbox clarify|accept|reject` (spec: cli-clarify): suggestion cards for Inbox items,
//! accepted, edited or rejected one answer per line from stdin.

use std::io::{BufRead, Write};
use std::process::ExitCode;

use lh_client::{Daemon, Error as Failure};
use lh_proto::{
    AcceptRequest, BatchClarifyRequest, ClarifyCard, ClarifyEdit, ClarifyFields, ClarifyOutcome,
    InboxItem,
};

use crate::chat::report;

/// Card lines: the item and the suggested fields.
pub fn card_text(c: &ClarifyCard) -> String {
    let s = &c.suggestion;
    let f = &s.fields;
    let mut out = vec![format!("«{}»", c.item.text.trim())];
    out.push(format!("  kind: {}", f.kind));
    let mut field = |label: &str, v: Option<String>| {
        if let Some(v) = v {
            out.push(format!("  {label}: {v}"));
        }
    };
    field("next action", f.next_action.clone());
    field(
        "project",
        f.project.as_ref().map(|p| {
            if s.project_id.is_some() {
                p.clone()
            } else {
                format!("{p} (new)")
            }
        }),
    );
    field("context", f.context.clone());
    field(
        "due",
        f.due.as_ref().map(|d| match (&d.display, &d.value) {
            (Some(x), _) | (None, Some(x)) => format!("{x} («{}»)", d.text),
            _ => format!(
                "? {} — one of {} («{}»)",
                d.question.clone().unwrap_or_default(),
                d.candidates.join(", "),
                d.text
            ),
        }),
    );
    field("waiting on", f.waiting_on.clone());
    field("energy", f.energy.clone());
    field("estimate", f.estimate_min.map(|m| format!("{m} min")));
    field(
        "two minutes or less",
        s.two_minute.then(|| "do it now and answer d".to_string()),
    );
    field("why", s.reason.clone());
    for w in &s.warnings {
        field("note", Some(w.clone()));
    }
    out.join("\n")
}

fn outcome_text(o: &ClarifyOutcome) -> String {
    match (&o.item, &o.project) {
        (Some(i), Some(p)) => format!("→ {} «{}» in project «{}»", i.status, i.title, p.outcome),
        (Some(i), None) => format!("→ {} «{}»", i.status, i.title),
        (None, _) => format!("→ {}", o.inbox.status),
    }
}

/// Reads answers line by line; `None` at end of input.
struct Answers<R: BufRead> {
    input: R,
}

impl<R: BufRead> Answers<R> {
    fn ask(&mut self, prompt: &str) -> Option<String> {
        print!("{prompt}");
        let _ = std::io::stdout().flush();
        let mut s = String::new();
        match self.input.read_line(&mut s) {
            Ok(0) | Err(_) => {
                println!();
                None
            }
            Ok(_) => Some(s.trim().to_string()),
        }
    }

    /// One field: Enter keeps, `-` clears.
    fn field(&mut self, label: &str, current: Option<String>) -> Option<Option<String>> {
        let shown = current.unwrap_or_default();
        let a = self.ask(&format!("  {label} [{shown}]: "))?;
        Some(match a.as_str() {
            "" => None,
            "-" => Some(String::new()),
            _ => Some(a),
        })
    }

    fn edit(&mut self, f: &ClarifyFields) -> Option<ClarifyEdit> {
        let due = f.due.as_ref().map(|d| {
            d.value
                .clone()
                .unwrap_or_else(|| format!("one of {}", d.candidates.join(", ")))
        });
        let kind = self.field(
            "kind (action/project/waiting/someday/reference/trash)",
            Some(f.kind.clone()),
        )?;
        let next_action = self.field("next action", f.next_action.clone())?;
        let project = self.field("project", f.project.clone())?;
        let context = self.field("context", f.context.clone())?;
        let due = self.field("due (date or phrase)", due)?;
        let waiting_on = self.field("waiting on", f.waiting_on.clone())?;
        let energy = self.field("energy (low/medium/high)", f.energy.clone())?;
        let estimate = self.field("estimate, min", f.estimate_min.map(|m| m.to_string()))?;
        Some(ClarifyEdit {
            kind,
            next_action,
            project,
            context,
            due,
            waiting_on,
            energy,
            estimate_min: estimate.map(|s| s.parse::<u32>().unwrap_or(0)),
        })
    }
}

fn hard_stop(f: &Failure) -> bool {
    matches!(f, Failure::Api(e) if matches!(e.error.code.as_str(), "module_disabled" | "no_model"))
        || matches!(f, Failure::NotRunning)
}

fn soft(f: &Failure) -> String {
    match f {
        Failure::Api(e) => format!("error [{}]: {}", e.error.code, e.error.message),
        Failure::Other(m) => format!("error: {m}"),
        Failure::NotRunning => "lhd is not running".into(),
    }
}

#[derive(Default)]
struct Tally {
    accepted: usize,
    done: usize,
    rejected: usize,
    skipped: usize,
    failed: usize,
}

pub async fn clarify(base: &str, ids: &[String], json: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    if json {
        let req = BatchClarifyRequest {
            ids: ids.to_vec(),
            ..BatchClarifyRequest::default()
        };
        return match d.clarify_batch(&req).await {
            Ok(b) => {
                println!("{}", serde_json::to_string_pretty(&b).expect("json"));
                ExitCode::SUCCESS
            }
            Err(f) => report(f, d.base()),
        };
    }
    let items: Vec<InboxItem> = if ids.is_empty() {
        match d.inbox("inbox").await {
            Ok(l) => l.items,
            Err(f) => return report(f, d.base()),
        }
    } else {
        let mut v = Vec::new();
        for id in ids {
            match d.inbox_item(id).await {
                Ok(it) => v.push(it),
                Err(f) => return report(f, d.base()),
            }
        }
        v
    };
    if items.is_empty() {
        println!("Inbox is empty.");
        return ExitCode::SUCCESS;
    }
    let stdin = std::io::stdin();
    let mut answers = Answers {
        input: stdin.lock(),
    };
    let mut t = Tally::default();
    let n = items.len();
    'items: for (i, it) in items.iter().enumerate() {
        println!("\n[{}/{n}] {}", i + 1, it.id);
        let card = match d.clarify(&it.id).await {
            Ok(c) => c,
            Err(f) if hard_stop(&f) => return report(f, d.base()),
            Err(f) => {
                eprintln!("{}", soft(&f));
                t.failed += 1;
                continue;
            }
        };
        println!("{}", card_text(&card));
        loop {
            let Some(a) = answers.ask("[a]ccept, [d]one now, [e]dit, [r]eject, [s]kip, [q]uit: ")
            else {
                break 'items;
            };
            let req = match a.as_str() {
                "a" => AcceptRequest::default(),
                "d" => AcceptRequest {
                    done: true,
                    ..AcceptRequest::default()
                },
                "e" => {
                    let Some(edit) = answers.edit(&card.suggestion.fields) else {
                        break 'items;
                    };
                    let chose = card
                        .suggestion
                        .fields
                        .due
                        .as_ref()
                        .zip(edit.due.as_ref())
                        .is_some_and(|(d, v)| d.candidates.contains(v));
                    let remember = chose
                        && !card.suggestion.rule_options.is_empty()
                        && answers
                            .ask("  remember this choice as a rule? [y/N]: ")
                            .is_some_and(|a| a.eq_ignore_ascii_case("y"));
                    AcceptRequest {
                        edit,
                        done: false,
                        remember_rule: remember,
                    }
                }
                "r" => {
                    match d.reject_card(&it.id).await {
                        Ok(_) => {
                            println!("→ rejected; the item stays in the Inbox");
                            t.rejected += 1;
                        }
                        Err(f) => {
                            eprintln!("{}", soft(&f));
                            t.failed += 1;
                        }
                    }
                    continue 'items;
                }
                "s" | "" => {
                    t.skipped += 1;
                    continue 'items;
                }
                "q" => break 'items,
                _ => continue,
            };
            let done = req.done;
            match d.accept_card(&it.id, &req).await {
                Ok(o) => {
                    println!("{}", outcome_text(&o));
                    for w in &o.warnings {
                        eprintln!("  warning: {w}");
                    }
                    if done {
                        t.done += 1;
                    } else {
                        t.accepted += 1;
                    }
                    continue 'items;
                }
                Err(f) if hard_stop(&f) => return report(f, d.base()),
                // e.g. an ambiguous due date: show why and ask again
                Err(f) => eprintln!("{}", soft(&f)),
            }
        }
    }
    println!(
        "\nAccepted {}, done {}, rejected {}, skipped {}, failed {}.",
        t.accepted, t.done, t.rejected, t.skipped, t.failed
    );
    ExitCode::SUCCESS
}

pub struct AcceptArgs {
    pub edit: ClarifyEdit,
    pub done: bool,
    pub remember_rule: bool,
    pub json: bool,
}

pub async fn accept(base: &str, id: &str, a: AcceptArgs) -> ExitCode {
    let d = Daemon::from_env(base);
    let req = AcceptRequest {
        edit: a.edit,
        done: a.done,
        remember_rule: a.remember_rule,
    };
    match d.accept_card(id, &req).await {
        Ok(o) if a.json => {
            println!("{}", serde_json::to_string_pretty(&o).expect("json"));
            ExitCode::SUCCESS
        }
        Ok(o) => {
            println!("{}", outcome_text(&o));
            for w in &o.warnings {
                eprintln!("warning: {w}");
            }
            ExitCode::SUCCESS
        }
        Err(f) => report(f, d.base()),
    }
}

pub async fn reject(base: &str, id: &str) -> ExitCode {
    let d = Daemon::from_env(base);
    match d.reject_card(id).await {
        Ok(_) => {
            println!("Rejected the suggestion; {id} stays in the Inbox");
            ExitCode::SUCCESS
        }
        Err(f) => report(f, d.base()),
    }
}
