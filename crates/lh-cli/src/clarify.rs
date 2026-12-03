//! `lh inbox clarify|accept|reject` (spec: cli-clarify): suggestion cards for Inbox items,
//! accepted, edited or rejected one answer per line from stdin.

use std::io::{BufRead, Write};
use std::process::ExitCode;

use lh_client::{Daemon, Error as Failure};
use lh_proto::{
    AcceptRequest, BatchClarifyRequest, ClarifyCard, ClarifyEdit, ClarifyFields, ClarifyOutcome,
    ClarifyPart, InboxItem, PartEdit,
};

use crate::chat::report;

/// Lines of one part's fields, indented.
fn part_lines(p: &ClarifyPart, indent: &str) -> Vec<String> {
    let f = &p.fields;
    let mut out = vec![format!("{indent}kind: {}", f.kind)];
    let mut field = |label: &str, v: Option<String>| {
        if let Some(v) = v {
            out.push(format!("{indent}{label}: {v}"));
        }
    };
    field("next action", f.next_action.clone());
    field(
        "project",
        f.project.as_ref().map(|pr| {
            if p.project_id.is_some() {
                pr.clone()
            } else {
                format!("{pr} (new)")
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
        p.two_minute.then(|| "do it now and answer d".to_string()),
    );
    field("why", p.reason.clone());
    out
}

/// Card lines: the item and the suggested fields (every part of a split card).
pub fn card_text(c: &ClarifyCard) -> String {
    let s = &c.suggestion;
    let parts = s.all_parts();
    let mut out = vec![format!("«{}»", c.item.text.trim())];
    if parts.len() == 1 {
        out.extend(part_lines(&parts[0], "  "));
    } else {
        for (i, p) in parts.iter().enumerate() {
            out.push(match &p.text {
                Some(t) => format!("  part {} «{t}»:", i + 1),
                None => format!("  part {}:", i + 1),
            });
            out.extend(part_lines(p, "    "));
        }
    }
    for w in &s.warnings {
        out.push(format!("  note: {w}"));
    }
    out.join("\n")
}

fn outcome_text(o: &ClarifyOutcome) -> String {
    let one = |i: &lh_proto::TaskItem| {
        let p = i.project_id.as_ref().and_then(|id| {
            o.projects
                .iter()
                .chain(o.project.iter())
                .find(|p| &p.id == id)
        });
        match p {
            Some(p) => format!("→ {} «{}» in project «{}»", i.status, i.title, p.outcome),
            None => format!("→ {} «{}»", i.status, i.title),
        }
    };
    if !o.items.is_empty() {
        return o.items.iter().map(one).collect::<Vec<_>>().join("\n");
    }
    match &o.item {
        Some(i) => one(i),
        None => format!("→ {}", o.inbox.status),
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
        Failure::Api(e) => {
            crate::lang::error_line(crate::lang::cached(), &e.error.code, &e.error.message)
        }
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
            let parts = card.suggestion.all_parts();
            // which part `d` and `e` apply to (asked only for a split card)
            let pick = |answers: &mut Answers<_>| -> Option<usize> {
                if parts.len() == 1 {
                    return Some(1);
                }
                loop {
                    let a = answers.ask(&format!("  which part [1-{}]: ", parts.len()))?;
                    match a.parse::<usize>() {
                        Ok(n) if (1..=parts.len()).contains(&n) => return Some(n),
                        _ => continue,
                    }
                }
            };
            let req = match a.as_str() {
                "a" => AcceptRequest::default(),
                "d" => {
                    let Some(n) = pick(&mut answers) else {
                        break 'items;
                    };
                    AcceptRequest {
                        parts: vec![PartEdit {
                            part: n,
                            done: true,
                            ..PartEdit::default()
                        }],
                        ..AcceptRequest::default()
                    }
                }
                "e" => {
                    let Some(n) = pick(&mut answers) else {
                        break 'items;
                    };
                    let p = &parts[n - 1];
                    let Some(edit) = answers.edit(&p.fields) else {
                        break 'items;
                    };
                    let chose = p
                        .fields
                        .due
                        .as_ref()
                        .zip(edit.due.as_ref())
                        .is_some_and(|(d, v)| d.candidates.contains(v));
                    let remember = chose
                        && !p.rule_options.is_empty()
                        && answers
                            .ask("  remember this choice as a rule? [y/N]: ")
                            .is_some_and(|a| a.eq_ignore_ascii_case("y"));
                    AcceptRequest {
                        parts: vec![PartEdit {
                            part: n,
                            edit,
                            done: false,
                            remember_rule: remember,
                        }],
                        ..AcceptRequest::default()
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
            let done = req.parts.iter().any(|p| p.done);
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
    /// The part (1-based) the changes apply to; part 1 by default.
    pub part: Option<usize>,
    pub json: bool,
}

pub async fn accept(base: &str, id: &str, a: AcceptArgs) -> ExitCode {
    let d = Daemon::from_env(base);
    let req = match a.part {
        None => AcceptRequest {
            edit: a.edit,
            done: a.done,
            remember_rule: a.remember_rule,
            parts: Vec::new(),
        },
        Some(n) => AcceptRequest {
            parts: vec![PartEdit {
                part: n,
                edit: a.edit,
                done: a.done,
                remember_rule: a.remember_rule,
            }],
            ..AcceptRequest::default()
        },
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

pub async fn reject(base: &str, id: &str, part: Option<usize>) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = match part {
        Some(n) => d.reject_part(id, n).await,
        None => d.reject_card(id).await,
    };
    match r {
        Ok(_) if part.is_some() => {
            println!(
                "Rejected part {} of the suggestion; the other parts stay",
                part.unwrap_or_default()
            );
            ExitCode::SUCCESS
        }
        Ok(_) => {
            println!("Rejected the suggestion; {id} stays in the Inbox");
            ExitCode::SUCCESS
        }
        Err(f) => report(f, d.base()),
    }
}
