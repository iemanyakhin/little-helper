//! `lh code <project> "<task>"` (spec: cli-code; change add-codex-executor): a code task through
//! the Codex app-server, run by the daemon; this command follows it and answers approvals.

use std::io::{BufRead, IsTerminal, Write};
use std::process::ExitCode;
use std::time::Duration;

use lh_client::Daemon;
use lh_proto::code::{CodeDecision, CodeJob, NewCodeJob};

use crate::chat::report;

/// Arguments of `lh code`.
#[derive(clap::Args, Debug)]
pub struct CodeArgs {
    /// A code project (id or name, see `lh project list`).
    pub project: String,
    /// What to do, in your words.
    pub task: String,
    /// A Codex model, or `auto` / `class:deep` / `chatgpt/<model>` through routing.
    #[arg(long)]
    pub model: Option<String>,
    /// Codex may read but not change files.
    #[arg(long)]
    pub read_only: bool,
    /// Approve every command and file change without asking.
    #[arg(long)]
    pub yes: bool,
    /// Start and print the job id without following it.
    #[arg(long)]
    pub detach: bool,
    /// Print the finished job as JSON.
    #[arg(long)]
    pub json: bool,
}

/// The part of a streamed message from byte `start` on; all of it when `start` is past the
/// end or not on a character boundary (the text was replaced, not grown).
fn unprinted(text: &str, start: usize) -> &str {
    text.get(start..).unwrap_or(text)
}

fn ask(question: &str) -> &'static str {
    if !std::io::stdin().is_terminal() {
        return "decline";
    }
    print!("{question} [y — да, a — да для всей задачи, N — нет] ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    match line.trim() {
        "y" | "Y" | "д" | "да" => "accept",
        "a" | "A" => "accept_for_session",
        _ => "decline",
    }
}

pub async fn run(base: &str, a: CodeArgs) -> ExitCode {
    let d = Daemon::from_env(base);
    let req = NewCodeJob {
        workspace: a.project,
        task: a.task,
        model: a.model,
        read_only: a.read_only,
    };
    let job: CodeJob = match d.post("/v1/code/jobs", &req).await {
        Ok(j) => j,
        Err(e) => return report(e, base),
    };
    if a.detach {
        println!("{}", job.id);
        return ExitCode::SUCCESS;
    }
    if !a.json {
        println!(
            "Codex в «{}» ({}, песочница {}{}).",
            job.workspace_name,
            job.path,
            job.sandbox,
            if job.network {
                ", сеть есть"
            } else {
                ", без сети"
            }
        );
    }
    let mut after = 0u64;
    let mut answered: Vec<String> = Vec::new();
    let mut in_message = false;
    let mut printed = 0usize;
    loop {
        let j: CodeJob = match d
            .get(&format!("/v1/code/jobs/{}?after={after}", job.id))
            .await
        {
            Ok(j) => j,
            Err(e) => return report(e, base),
        };
        for e in &j.events {
            after = after.max(e.seq);
            if a.json {
                continue;
            }
            match e.kind.as_str() {
                "message" => {
                    // a message event comes again with its grown text and a new seq
                    // while Codex streams it: print only the part not printed yet
                    let start = if in_message { printed } else { 0 };
                    print!("{}", unprinted(&e.text, start));
                    printed = e.text.len();
                    in_message = true;
                }
                k => {
                    if in_message {
                        println!();
                        in_message = false;
                    }
                    match k {
                        "command" => println!("  {}", e.text),
                        "file_change" => println!("  изменён: {}", e.text),
                        "error" => println!("  ошибка: {}", e.text),
                        "status" | "approval" => {}
                        _ => println!("  {}", e.text),
                    }
                }
            }
            let _ = std::io::stdout().flush();
        }
        for ap in &j.approvals {
            if answered.contains(&ap.id) {
                continue;
            }
            answered.push(ap.id.clone());
            if in_message {
                println!();
                in_message = false;
            }
            let what = match ap.kind.as_str() {
                "command" => format!(
                    "Codex хочет выполнить: {}",
                    ap.command.as_deref().unwrap_or("?")
                ),
                _ => "Codex хочет изменить файлы".to_string(),
            };
            let reason = ap
                .reason
                .as_deref()
                .map(|r| format!(" ({r})"))
                .unwrap_or_default();
            let decision = if a.yes {
                println!("{what}{reason} — разрешено (--yes)");
                "accept"
            } else {
                ask(&format!("{what}{reason}. Разрешить?"))
            };
            let r: Result<CodeJob, _> = d
                .post(
                    &format!("/v1/code/jobs/{}/approvals/{}", job.id, ap.id),
                    &CodeDecision {
                        decision: decision.into(),
                    },
                )
                .await;
            if let Err(e) = r {
                return report(e, base);
            }
        }
        if j.finished_at.is_some() {
            if in_message {
                println!();
            }
            let full: CodeJob = match d.get(&format!("/v1/code/jobs/{}", job.id)).await {
                Ok(j) => j,
                Err(e) => return report(e, base),
            };
            if a.json {
                println!("{}", serde_json::to_string_pretty(&full).expect("json"));
            } else {
                let tokens = match (full.input_tokens, full.output_tokens) {
                    (Some(i), Some(o)) => format!(", токены {i}/{o}"),
                    _ => String::new(),
                };
                match full.status.as_str() {
                    "completed" => println!("Готово{tokens}."),
                    "interrupted" => println!("Остановлено{tokens}."),
                    _ => println!(
                        "Не получилось: {}",
                        full.error.as_deref().unwrap_or("ошибка Codex")
                    ),
                }
                if let Some(diff) = &full.diff {
                    println!("\n{diff}");
                }
            }
            return if full.status == "completed" {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            };
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}
