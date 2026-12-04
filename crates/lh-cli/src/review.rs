//! `lh review [--fresh] [--json]`, `lh review accept|skip|step|finish|list` (spec: cli-review).

use std::process::ExitCode;

use clap::Subcommand;
use lh_client::{Daemon, Error as Failure};
use lh_core::tr;
use lh_proto::review::{AcceptProposal, NewReview, Review, ReviewList};
use serde_json::json;

use crate::chat::report;
use crate::lang::{Lang, t};

#[derive(Subcommand, Debug)]
pub enum ReviewCommand {
    /// Accept a proposal by its number.
    Accept {
        id: String,
        /// The next action (for «set the next action»).
        #[arg(long)]
        title: Option<String>,
        /// Another date for «move to»: ISO date or a phrase.
        #[arg(long)]
        date: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Skip a proposal.
    Skip {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Mark a step as gone through (inbox, actions, waiting, projects, someday, calendar, goals).
    Step {
        step: String,
        #[arg(long)]
        json: bool,
    },
    /// Finish the review: pending proposals are skipped.
    Finish {
        #[arg(long)]
        json: bool,
    },
    /// Past reviews, newest first.
    List {
        #[arg(long)]
        json: bool,
    },
}

fn json_out<T: serde::Serialize>(v: &T) {
    println!("{}", serde_json::to_string_pretty(v).expect("json"));
}

/// The review as text: the intro, then each step with its entries and numbered proposals.
/// `2026-12-02T…` → «2 декабря» / «2 December»; the text itself when it is not a date.
fn day_month(stamp: &str, l: Lang) -> String {
    let Some(d) = stamp
        .get(..10)
        .and_then(|s| s.parse::<jiff::civil::Date>().ok())
    else {
        return stamp.to_string();
    };
    let m = d.month() as usize - 1;
    match l {
        Lang::Ru => format!("{} {}", d.day(), lh_time::cal::RU_MON_GEN[m]),
        Lang::En => format!("{} {}", d.day(), lh_time::cal::EN_MON[m]),
    }
}

pub fn render(r: &Review, l: Lang) -> String {
    let mut out = vec![r.intro.clone()];
    if let Some(why) = &r.fallback {
        out.push(tr!(l, "cli.brief.plain", why = why));
    }
    for (i, s) in r.steps.iter().enumerate() {
        out.push(String::new());
        let done = if s.done {
            format!(" {}", t(l, "cli.review.done_mark"))
        } else {
            String::new()
        };
        out.push(format!("{}. {}{done}", i + 1, s.title));
        if let Some(n) = &s.note {
            out.push(format!("   {n}"));
        }
        out.push(format!("   {}", s.question));
        for e in &s.entries {
            let detail = e
                .detail
                .as_deref()
                .map(|d| format!(" — {d}"))
                .unwrap_or_default();
            out.push(format!("   • {}{detail}", e.title));
            let props: Vec<String> = e
                .proposals
                .iter()
                .map(|p| {
                    let mark = match p.status.as_str() {
                        "accepted" => " ✓",
                        "skipped" => " –",
                        "failed" => " ✗",
                        _ => "",
                    };
                    format!(
                        "{}{mark}",
                        tr!(l, "cli.review.proposal", id = p.id, label = p.label)
                    )
                })
                .collect();
            if !props.is_empty() {
                out.push(format!("     {}", props.join("  ")));
            }
        }
    }
    out.push(String::new());
    out.push(t(l, "cli.review.hint").into());
    out.join("\n")
}

fn label(r: &Review, pid: &str) -> String {
    r.steps
        .iter()
        .flat_map(|s| &s.entries)
        .find_map(|e| {
            e.proposals
                .iter()
                .find(|p| p.id == pid)
                .map(|p| format!("{} — {}", e.title, p.label))
        })
        .unwrap_or_else(|| pid.to_string())
}

async fn open(d: &Daemon) -> Result<Option<Review>, Failure> {
    match d.get::<Review>("/v1/reviews/current").await {
        Ok(r) => Ok(Some(r)),
        Err(Failure::Api(e)) if e.error.code == "not_found" => Ok(None),
        Err(e) => Err(e),
    }
}

pub async fn run(base: &str, cmd: Option<ReviewCommand>, fresh: bool, json: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    let l = crate::lang::get(&d).await;
    let r: Result<(), Failure> = async {
        let Some(cmd) = cmd else {
            let before = if fresh { None } else { open(&d).await? };
            let r: Review = d.post("/v1/reviews", &NewReview { fresh }).await?;
            if json {
                json_out(&r);
            } else {
                if before.is_some_and(|b| b.id == r.id) {
                    // continued, not new: say from when its facts are and how to start over
                    println!(
                        "{}\n",
                        tr!(l, "cli.review.continued", date = day_month(&r.as_of, l))
                    );
                }
                println!("{}", render(&r, l));
            }
            return Ok(());
        };
        if let ReviewCommand::List { json } = cmd {
            let list: ReviewList = d.get("/v1/reviews").await?;
            if json {
                json_out(&list);
            } else {
                for r in &list.reviews {
                    println!(
                        "{}  {}  {}  +{} −{}",
                        r.created_at.get(..10).unwrap_or(&r.created_at),
                        r.status,
                        r.trigger,
                        r.outcome.accepted,
                        r.outcome.skipped
                    );
                }
            }
            return Ok(());
        }
        let Some(cur) = open(&d).await? else {
            println!("{}", t(l, "cli.review.none"));
            return Ok(());
        };
        let base = format!("/v1/reviews/{}", cur.id);
        let (r, msg, json): (Review, String, bool) = match cmd {
            ReviewCommand::Accept {
                id,
                title,
                date,
                json,
            } => {
                let r = d
                    .post(
                        &format!("{base}/proposals/{id}/accept"),
                        &AcceptProposal { title, date },
                    )
                    .await?;
                (
                    r,
                    tr!(l, "cli.review.accepted", label = label(&cur, &id)),
                    json,
                )
            }
            ReviewCommand::Skip { id, json } => {
                let r = d
                    .post(&format!("{base}/proposals/{id}/skip"), &json!({}))
                    .await?;
                (
                    r,
                    tr!(l, "cli.review.skipped", label = label(&cur, &id)),
                    json,
                )
            }
            ReviewCommand::Step { step, json } => {
                let r: Review = d
                    .post(&format!("{base}/steps/{step}/done"), &json!({}))
                    .await?;
                let title = r
                    .steps
                    .iter()
                    .find(|s| s.id == step)
                    .map(|s| s.title.clone())
                    .unwrap_or(step);
                (r, tr!(l, "cli.review.step_done", step = title), json)
            }
            ReviewCommand::Finish { json } => {
                let r: Review = d.post(&format!("{base}/complete"), &json!({})).await?;
                let m = tr!(
                    l,
                    "cli.review.finished",
                    accepted = r.outcome.accepted,
                    skipped = r.outcome.skipped
                );
                (r, m, json)
            }
            ReviewCommand::List { .. } => unreachable!("handled above"),
        };
        if json {
            json_out(&r);
        } else {
            println!("{msg}");
        }
        Ok(())
    }
    .await;
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => report(e, d.base()),
    }
}
