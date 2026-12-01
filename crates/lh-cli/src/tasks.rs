//! `lh actions`, `lh projects`, `lh waiting`, `lh someday`, `lh done` (spec: cli-tasks).

use std::process::ExitCode;

use lh_client::{Daemon, Error as Failure};
use lh_proto::{SuggestedDate, TaskItem};

use crate::chat::report;

fn print_json<T: serde::Serialize>(v: &T) {
    println!("{}", serde_json::to_string_pretty(v).expect("json"));
}

fn date(d: &SuggestedDate) -> String {
    d.value
        .clone()
        .map(|v| v.get(..16).unwrap_or(&v).replace('T', " "))
        .unwrap_or_else(|| format!("one of {}", d.candidates.join(", ")))
}

/// One item line: id, title and what matters for choosing it.
fn line(it: &TaskItem) -> String {
    let mut extra = Vec::new();
    if let Some(d) = &it.due {
        extra.push(format!("due {}", date(d)));
    }
    if let Some(d) = &it.defer_until {
        extra.push(format!("from {}", date(d)));
    }
    if let Some(m) = it.estimate_min {
        extra.push(format!("{m} min"));
    }
    if let Some(e) = &it.energy {
        extra.push(format!("energy {e}"));
    }
    let extra = if extra.is_empty() {
        String::new()
    } else {
        format!("  [{}]", extra.join(", "))
    };
    format!("{}  {}{extra}", it.id, it.title)
}

async fn run<F>(base: &str, f: F) -> ExitCode
where
    F: AsyncFnOnce(&Daemon) -> Result<(), Failure>,
{
    let d = Daemon::from_env(base);
    match f(&d).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => report(e, d.base()),
    }
}

/// Filters of `lh actions`.
pub struct ActionsArgs {
    pub contexts: Vec<String>,
    pub time: Option<String>,
    pub energy: Option<String>,
    pub now: bool,
    pub deferred: bool,
    pub limit: Option<usize>,
    pub json: bool,
}

pub async fn actions(base: &str, a: ActionsArgs) -> ExitCode {
    let ranked = a.now || !a.contexts.is_empty() || a.time.is_some() || a.energy.is_some();
    run(base, async |d: &Daemon| {
        if ranked {
            let n = d
                .what_now(&a.contexts, a.time.as_deref(), a.energy.as_deref(), a.limit)
                .await?;
            if a.json {
                print_json(&n);
                return Ok(());
            }
            if n.actions.is_empty() {
                println!("Nothing fits these filters.");
            }
            for (i, r) in n.actions.iter().enumerate() {
                println!("{}. {}", i + 1, line(&r.item));
                let mut why = r.reasons.clone();
                if let Some(p) = &r.project {
                    why.insert(0, format!("project «{}»", p.outcome));
                }
                if !why.is_empty() {
                    println!("   {}", why.join("; "));
                }
            }
            if n.total > n.actions.len() {
                println!(
                    "({} of {} shown; --limit for more)",
                    n.actions.len(),
                    n.total
                );
            }
            for p in &n.stalled_projects {
                println!("! project «{}» has no next action", p.outcome);
            }
            return Ok(());
        }
        let l = d.next_actions(a.deferred).await?;
        if a.json {
            print_json(&l);
            return Ok(());
        }
        if l.groups.is_empty() {
            println!("No next actions.");
        }
        for g in &l.groups {
            println!("{}", g.context.as_deref().unwrap_or("(no context)"));
            for it in &g.items {
                println!("  {}", line(it));
            }
        }
        Ok(())
    })
    .await
}

pub async fn projects(base: &str, all: bool, json: bool) -> ExitCode {
    run(base, async |d: &Daemon| {
        let rows = d.project_rows(if all { "all" } else { "active" }).await?;
        if json {
            print_json(&rows);
            return Ok(());
        }
        if rows.projects.is_empty() {
            println!("No projects.");
        }
        for r in &rows.projects {
            let status = if all {
                format!("{}  ", r.project.status)
            } else {
                String::new()
            };
            let mut counts = format!("{} next", r.next_actions);
            if r.waiting > 0 {
                counts.push_str(&format!(", {} waiting", r.waiting));
            }
            let flag = if r.stalled { "  ! no next action" } else { "" };
            println!(
                "{}  {status}{}  ({counts}){flag}",
                r.project.id, r.project.outcome
            );
        }
        Ok(())
    })
    .await
}

pub async fn waiting(base: &str, json: bool) -> ExitCode {
    run(base, async |d: &Daemon| {
        let w = d.waiting().await?;
        if json {
            print_json(&w);
            return Ok(());
        }
        if w.items.is_empty() {
            println!("Nothing to wait for.");
        }
        for r in &w.items {
            let it = &r.item;
            let who = it.waiting_on.as_deref().unwrap_or("?");
            let when = it
                .due
                .as_ref()
                .map(|d| format!("  follow up {}", date(d)))
                .unwrap_or_default();
            let flag = if r.overdue { "  ! overdue" } else { "" };
            println!("{}  {who}: {}{when}{flag}", it.id, it.title);
        }
        Ok(())
    })
    .await
}

pub async fn someday(base: &str, json: bool) -> ExitCode {
    run(base, async |d: &Daemon| {
        let s = d.someday().await?;
        if json {
            print_json(&s);
            return Ok(());
        }
        if s.items.is_empty() && s.projects.is_empty() {
            println!("The someday list is empty.");
        }
        for p in &s.projects {
            println!("{}  project: {}", p.id, p.outcome);
        }
        for it in &s.items {
            println!("{}", line(it));
        }
        Ok(())
    })
    .await
}

pub async fn done(base: &str, id: &str, json: bool) -> ExitCode {
    run(base, async |d: &Daemon| {
        let c = d.complete_task(id).await?;
        if json {
            print_json(&c);
            return Ok(());
        }
        println!("Done: {}", c.item.title);
        if c.project_stalled
            && let Some(p) = &c.project
        {
            println!(
                "Project «{}» has no next action now: add one (lh capture, or ask in chat).",
                p.outcome
            );
        }
        Ok(())
    })
    .await
}
