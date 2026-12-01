//! `lh brief [--now] [--date YYYY-MM-DD] [--json]` (spec: cli-brief).

use std::process::ExitCode;

use lh_client::{Daemon, Error as Failure};
use lh_proto::brief::Brief;

use crate::chat::report;

fn print(b: &Brief, json: bool) {
    if json {
        println!("{}", serde_json::to_string_pretty(b).expect("json"));
        return;
    }
    println!("{}", b.text);
    if let Some(why) = &b.fallback {
        println!("\n(plain text: {why})");
    }
    for d in b.deliveries.iter().filter(|d| d.status != "delivered") {
        println!(
            "{}: not delivered — {}",
            d.channel,
            d.error.as_deref().unwrap_or("unknown error")
        );
    }
}

pub async fn run(base: &str, now: bool, date: Option<String>, json: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    let r: Result<Option<Brief>, Failure> = if now {
        d.create_brief(date.as_deref()).await.map(Some)
    } else if let Some(day) = date.as_deref() {
        d.briefs(Some(day), Some(1))
            .await
            .map(|l| l.briefs.into_iter().next())
    } else {
        match d.brief_today().await {
            Ok(b) => Ok(Some(b)),
            Err(Failure::Api(e)) if e.error.code == "not_found" => Ok(None),
            Err(e) => Err(e),
        }
    };
    match r {
        Ok(Some(b)) => {
            print(&b, json);
            ExitCode::SUCCESS
        }
        Ok(None) => {
            let day = date.as_deref().unwrap_or("today");
            let flag = date
                .as_deref()
                .map(|d| format!(" --date {d}"))
                .unwrap_or_default();
            println!("No brief for {day} yet. Build one now: lh brief --now{flag}");
            ExitCode::SUCCESS
        }
        Err(e) => report(e, d.base()),
    }
}
