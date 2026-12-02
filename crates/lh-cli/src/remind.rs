//! `lh remind <text…> [--at <when>]`, `lh reminders [--all] [--json]`,
//! `lh reminders cancel <id>` (spec: cli-reminders).

use std::process::ExitCode;

use clap::Subcommand;
use lh_client::{Daemon, Error as Failure};
use lh_core::tr;
use lh_proto::reminders::{NewReminder, Reminder, ReminderList};

use crate::chat::report;
use crate::lang::{Lang, t};

#[derive(Subcommand, Debug)]
pub enum RemindersCommand {
    /// Cancel a reminder that has not gone out.
    Cancel {
        id: String,
        #[arg(long)]
        json: bool,
    },
}

fn json_out<T: serde::Serialize>(v: &T) {
    println!("{}", serde_json::to_string_pretty(v).expect("json"));
}

/// `2026-12-03 10:00`.
fn short(due: &str) -> String {
    match (due.get(..10), due.get(11..16)) {
        (Some(d), Some(t)) => format!("{d} {t}"),
        _ => due.to_string(),
    }
}

fn line(r: &Reminder) -> String {
    let why = r
        .reason
        .as_deref()
        .map(|w| format!(" ({w})"))
        .unwrap_or_default();
    format!(
        "{}  {}  {}{why}  {}  [{}]",
        short(&r.due),
        r.status,
        r.kind,
        r.text,
        r.id
    )
}

pub async fn remind(base: &str, text: Vec<String>, at: Option<String>, json: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    let req = NewReminder {
        text: text.join(" "),
        when: at,
    };
    match d.post::<Reminder>("/v1/reminders", &req).await {
        Ok(r) => {
            if json {
                json_out(&r);
            } else {
                let l: Lang = crate::lang::get(&d).await;
                println!(
                    "{}",
                    tr!(l, "cli.remind.added", when = short(&r.due), text = r.text)
                );
            }
            ExitCode::SUCCESS
        }
        Err(e) => report(e, d.base()),
    }
}

pub async fn reminders(
    base: &str,
    cmd: Option<RemindersCommand>,
    all: bool,
    json: bool,
) -> ExitCode {
    let d = Daemon::from_env(base);
    let r: Result<(), Failure> = async {
        let l = crate::lang::get(&d).await;
        match cmd {
            Some(RemindersCommand::Cancel { id, json }) => {
                let r: Reminder = d.delete(&format!("/v1/reminders/{id}")).await?;
                if json {
                    json_out(&r);
                } else {
                    println!("{}", tr!(l, "cli.reminders.cancelled", id = r.id));
                }
            }
            None => {
                let path = if all {
                    "/v1/reminders".to_string()
                } else {
                    "/v1/reminders?status=scheduled,held,folded".to_string()
                };
                let list: ReminderList = d.get(&path).await?;
                if json {
                    json_out(&list);
                } else if list.reminders.is_empty() {
                    println!("{}", t(l, "cli.reminders.none"));
                } else {
                    let mut v = list.reminders;
                    v.reverse();
                    for r in &v {
                        println!("{}", line(r));
                    }
                }
            }
        }
        Ok(())
    }
    .await;
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => report(e, d.base()),
    }
}
