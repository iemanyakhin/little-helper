//! `lh capture` and `lh inbox list|show|rm` (spec: cli-capture).

use std::io::{IsTerminal, Read};
use std::path::PathBuf;
use std::process::ExitCode;

use base64::Engine;
use lh_client::{Daemon, Error as Failure};
use lh_proto::{InboxItem, InboxSource, NewAttachment, NewInboxItem};

use crate::chat::report;
use crate::lang::{Lang, t};
use lh_core::tr;

/// Text of a capture: the words, or stdin when there are none (or only `-`) and stdin is not a
/// terminal.
fn capture_text(words: &[String]) -> std::io::Result<String> {
    if !(words.is_empty() || words.len() == 1 && words[0] == "-") {
        return Ok(words.join(" "));
    }
    let stdin = std::io::stdin();
    if stdin.is_terminal() {
        return Ok(String::new());
    }
    let mut s = String::new();
    stdin.lock().read_to_string(&mut s)?;
    Ok(s)
}

fn describe_due(it: &InboxItem, l: Lang) -> Option<String> {
    let s = it.suggested_due.as_ref()?;
    let what = match (&s.display, s.candidates.is_empty()) {
        (Some(d), _) => d.clone(),
        (None, false) => tr!(l, "value.one_of_to_clarify", list = s.candidates.join(", ")),
        (None, true) => return None,
    };
    Some(format!("{what} (\"{}\")", s.text))
}

pub async fn capture(base: &str, words: &[String], files: &[PathBuf], json: bool) -> ExitCode {
    let text = match capture_text(words) {
        Ok(t) => t.trim().to_string(),
        Err(e) => {
            eprintln!("error: cannot read stdin: {e}");
            return ExitCode::from(1);
        }
    };
    let mut attachments = Vec::new();
    for f in files {
        match std::fs::read(f) {
            Ok(bytes) => attachments.push(NewAttachment {
                name: f
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "file".into()),
                data_base64: base64::engine::general_purpose::STANDARD.encode(bytes),
            }),
            Err(e) => {
                eprintln!("error: cannot read {}: {e}", f.display());
                return ExitCode::from(1);
            }
        }
    }
    if text.is_empty() && attachments.is_empty() {
        eprintln!("error: nothing to capture: give the text as arguments or on stdin, or a --file");
        return ExitCode::from(1);
    }
    let d = Daemon::from_env(base);
    let req = NewInboxItem {
        text,
        source: Some(InboxSource {
            channel: "cli".into(),
            reference: None,
        }),
        attachments,
    };
    let r = async {
        let it = d.capture(&req).await?;
        if json {
            println!("{}", serde_json::to_string_pretty(&it).expect("json"));
            return Ok(ExitCode::SUCCESS);
        }
        let l = crate::lang::get(&d).await;
        println!("{}", tr!(l, "cli.capture.done", id = it.id));
        if let Some(due) = describe_due(&it, l) {
            println!("{}", tr!(l, "cli.capture.suggested", due = due));
        }
        for a in &it.attachments {
            println!(
                "{}",
                tr!(l, "cli.capture.attached", name = a.name, size = a.size)
            );
        }
        // a hint only: a failure to read modules does not fail the capture
        if let Ok(m) = d.modules().await
            && m.modules
                .iter()
                .any(|m| m.id == "productivity" && !m.enabled)
        {
            println!("{}", t(l, "cli.capture.module_off"));
        }
        Ok::<_, Failure>(ExitCode::SUCCESS)
    }
    .await;
    match r {
        Ok(c) => c,
        Err(f) => report(f, d.base()),
    }
}

fn first_line(s: &str, max: usize) -> String {
    let line = s.lines().next().unwrap_or("");
    let mut out: String = line.chars().take(max).collect();
    if line.chars().count() > max || s.lines().nth(1).is_some() {
        out.push('…');
    }
    out
}

pub async fn list(base: &str, status: &str, json: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    match d.inbox(status).await {
        Ok(l) if json => {
            println!("{}", serde_json::to_string_pretty(&l.items).expect("json"));
            ExitCode::SUCCESS
        }
        Ok(l) => {
            let lang = crate::lang::get(&d).await;
            if l.items.is_empty() {
                println!("{}", t(lang, "cli.inbox.empty"));
            }
            let tz = crate::localtime::user_zone(&d).await;
            for it in &l.items {
                let mut extra = String::new();
                if let Some(v) = it.suggested_due.as_ref().and_then(|s| s.display.clone()) {
                    extra.push_str(&format!("  [{v}]"));
                }
                if !it.attachments.is_empty() {
                    extra.push_str(&tr!(lang, "cli.inbox.files", n = it.attachments.len()));
                }
                let status = if status == "inbox" {
                    String::new()
                } else {
                    format!("{}  ", it.status)
                };
                println!(
                    "{}  {status}{}  {}{extra}",
                    it.id,
                    crate::localtime::minutes(&it.created_at, &tz),
                    first_line(&it.text, 70)
                );
            }
            ExitCode::SUCCESS
        }
        Err(f) => report(f, d.base()),
    }
}

pub async fn show(base: &str, id: &str, json: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    match d.inbox_item(id).await {
        Ok(it) if json => {
            println!("{}", serde_json::to_string_pretty(&it).expect("json"));
            ExitCode::SUCCESS
        }
        Ok(it) => {
            let l = crate::lang::get(&d).await;
            println!("{}", it.text);
            println!();
            println!("id: {}", it.id);
            println!("{}: {}", t(l, "cli.inbox.status"), it.status);
            let src = match &it.source.reference {
                Some(r) => format!("{} ({r})", it.source.channel),
                None => it.source.channel.clone(),
            };
            println!("{}: {src}", t(l, "cli.inbox.source"));
            let tz = crate::localtime::user_zone(&d).await;
            println!(
                "{}: {}",
                t(l, "cli.inbox.captured"),
                crate::localtime::minutes(&it.created_at, &tz)
            );
            if let Some(due) = describe_due(&it, l) {
                println!("{}", tr!(l, "cli.capture.suggested", due = due));
            }
            if let Some(u) = &it.uncovered {
                println!("{}", tr!(l, "cli.inbox.uncovered", phrase = u));
            }
            let data = lh_platform::paths::current().data;
            for a in &it.attachments {
                println!(
                    "{} {}",
                    tr!(l, "cli.capture.attached", name = a.name, size = a.size),
                    data.join(&a.path).display()
                );
            }
            ExitCode::SUCCESS
        }
        Err(f) => report(f, d.base()),
    }
}

pub async fn rm(base: &str, id: &str) -> ExitCode {
    let d = Daemon::from_env(base);
    match d.delete_inbox_item(id).await {
        Ok(_) => {
            println!(
                "{}",
                tr!(crate::lang::get(&d).await, "cli.inbox.deleted", id = id)
            );
            ExitCode::SUCCESS
        }
        Err(f) => report(f, d.base()),
    }
}
