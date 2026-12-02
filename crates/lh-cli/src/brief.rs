//! `lh brief [--now] [--date YYYY-MM-DD] [--json]` (spec: cli-brief).

use std::process::ExitCode;

use lh_client::{Daemon, Error as Failure};
use lh_proto::brief::Brief;

use crate::chat::report;
use crate::lang::{Lang, t};
use lh_core::tr;

fn print(b: &Brief, json: bool, l: Lang) {
    if json {
        println!("{}", serde_json::to_string_pretty(b).expect("json"));
        return;
    }
    println!("{}", b.text);
    if let Some(why) = &b.fallback {
        println!("\n{}", tr!(l, "cli.brief.plain", why = why));
    }
    for d in b.deliveries.iter().filter(|d| d.status != "delivered") {
        println!(
            "{}",
            tr!(
                l,
                "cli.brief.not_delivered",
                channel = d.channel,
                error = d
                    .error
                    .as_deref()
                    .unwrap_or(t(l, "cli.brief.unknown_error"))
            )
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
            let l = if json {
                Lang::default()
            } else {
                crate::lang::get(&d).await
            };
            print(&b, json, l);
            ExitCode::SUCCESS
        }
        Ok(None) => {
            let l = crate::lang::get(&d).await;
            let day = date.as_deref().unwrap_or(t(l, "cli.brief.today"));
            let flag = date
                .as_deref()
                .map(|d| format!(" --date {d}"))
                .unwrap_or_default();
            println!("{}", tr!(l, "cli.brief.none", day = day, flag = flag));
            ExitCode::SUCCESS
        }
        Err(e) => report(e, d.base()),
    }
}
