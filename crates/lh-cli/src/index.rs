//! `lh index status|add|rm|rebuild` and `lh search` (spec: cli-index; change add-file-index).

use std::process::ExitCode;
use std::time::Duration;

use clap::Subcommand;
use lh_client::Daemon;
use lh_proto::files::{IndexRootRequest, IndexStatus, SearchResponse};

use crate::chat::report;

#[derive(Subcommand, Debug)]
pub enum IndexCommand {
    /// What the index holds: state, files, folders, read errors.
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Index a folder too (project folders are indexed automatically).
    Add {
        folder: String,
        #[arg(long)]
        json: bool,
    },
    /// Stop indexing a folder added with `lh index add`.
    Rm {
        folder: String,
        #[arg(long)]
        json: bool,
    },
    /// Drop the index and build it again.
    Rebuild {
        /// Return at once instead of following the progress.
        #[arg(long)]
        no_wait: bool,
        #[arg(long)]
        json: bool,
    },
}

/// Percent-encode a query value (RFC 3986 unreserved characters kept).
pub fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn absolute(folder: &str) -> String {
    let p = std::path::Path::new(folder);
    if p.is_relative() && !folder.starts_with('~') {
        std::env::current_dir()
            .map(|c| c.join(p).display().to_string())
            .unwrap_or_else(|_| folder.to_string())
    } else {
        folder.to_string()
    }
}

fn json_out<T: serde::Serialize>(v: &T) {
    println!("{}", serde_json::to_string_pretty(v).expect("json"));
}

fn size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} МиБ", bytes as f64 / 1024.0 / 1024.0)
    } else {
        format!("{} КиБ", bytes.div_ceil(1024))
    }
}

fn print_status(s: &IndexStatus) {
    let state = match s.state.as_str() {
        "idle" => "готов",
        "indexing" => "индексирует",
        "off" => "выключен (index.enabled: false)",
        "error" => "недоступен",
        other => other,
    };
    println!("Индекс: {state}");
    if let Some(m) = &s.message {
        println!("  {m}");
    }
    if let Some(p) = &s.progress {
        println!("  {}: {} из {}", p.phase, p.done, p.total);
    }
    println!(
        "Файлов: {}, фрагментов: {}, ошибок чтения: {}, размер: {}{}",
        s.files,
        s.chunks,
        s.errors,
        size(s.bytes),
        if s.watching {
            ", следит за изменениями"
        } else {
            ""
        }
    );
    if let Some(l) = &s.last {
        println!(
            "Последний проход: {} — прочитано {}, без изменений {}, удалено {}, ошибок {} за {} мс",
            l.finished_at, l.indexed, l.unchanged, l.removed, l.errors, l.millis
        );
    }
    if s.roots.is_empty() {
        println!("Папок нет. Добавить: lh index add <папка> (папки проектов добавляются сами).");
    } else {
        println!("Папки:");
        for r in &s.roots {
            let src = match (&r.source[..], &r.project_name) {
                ("project", Some(n)) => format!("проект «{n}»"),
                _ => "настройки".into(),
            };
            println!(
                "  {} — {src}, файлов {}{}{}",
                r.path,
                r.files,
                if r.errors > 0 {
                    format!(", ошибок {}", r.errors)
                } else {
                    String::new()
                },
                if r.exists { "" } else { " (папки нет)" }
            );
        }
    }
    if !s.recent_errors.is_empty() {
        println!("Не прочитаны:");
        for e in &s.recent_errors {
            println!("  {}: {}", e.path, e.error);
        }
    }
}

pub async fn run(base: &str, cmd: IndexCommand) -> ExitCode {
    let d = Daemon::from_env(base);
    match cmd {
        IndexCommand::Status { json } => match d.get::<IndexStatus>("/v1/index").await {
            Ok(s) if json => {
                json_out(&s);
                ExitCode::SUCCESS
            }
            Ok(s) => {
                print_status(&s);
                ExitCode::SUCCESS
            }
            Err(e) => report(e, base),
        },
        IndexCommand::Add { folder, json } => {
            let req = IndexRootRequest {
                path: absolute(&folder),
            };
            match d.post::<IndexStatus>("/v1/index/roots", &req).await {
                Ok(s) if json => {
                    json_out(&s);
                    ExitCode::SUCCESS
                }
                Ok(_) => {
                    println!("Папка добавлена в индекс: {}", req.path);
                    println!("Индексация идёт в фоне; ход: lh index status.");
                    ExitCode::SUCCESS
                }
                Err(e) => report(e, base),
            }
        }
        IndexCommand::Rm { folder, json } => {
            let path = absolute(&folder);
            match d
                .delete::<IndexStatus>(&format!("/v1/index/roots?path={}", encode(&path)))
                .await
            {
                Ok(s) if json => {
                    json_out(&s);
                    ExitCode::SUCCESS
                }
                Ok(_) => {
                    println!("Папка больше не индексируется: {path}");
                    ExitCode::SUCCESS
                }
                Err(e) => report(e, base),
            }
        }
        IndexCommand::Rebuild { no_wait, json } => {
            let s = match d
                .post::<IndexStatus>("/v1/index/rebuild", &serde_json::json!({}))
                .await
            {
                Ok(s) => s,
                Err(e) => return report(e, base),
            };
            if no_wait {
                if json {
                    json_out(&s);
                } else {
                    println!("Индекс перестраивается в фоне; ход: lh index status.");
                }
                return ExitCode::SUCCESS;
            }
            // wait for the rebuild to start and finish (the status shows `indexing` meanwhile)
            let started = s.last.as_ref().map(|l| l.finished_at.clone());
            let deadline = std::time::Instant::now() + Duration::from_secs(3600);
            loop {
                tokio::time::sleep(Duration::from_millis(500)).await;
                let s = match d.get::<IndexStatus>("/v1/index").await {
                    Ok(s) => s,
                    Err(e) => return report(e, base),
                };
                let finished = s.state != "indexing"
                    && s.last.as_ref().map(|l| l.finished_at.clone()) != started;
                if finished || s.state == "off" || s.state == "error" {
                    if json {
                        json_out(&s);
                    } else {
                        print_status(&s);
                    }
                    return ExitCode::SUCCESS;
                }
                if !json && let Some(p) = &s.progress {
                    eprint!("\r{}: {} из {}   ", p.phase, p.done, p.total);
                }
                if std::time::Instant::now() > deadline {
                    eprintln!("error: the rebuild did not finish within an hour");
                    return ExitCode::from(1);
                }
            }
        }
    }
}

/// `lh search <query>`.
pub async fn search(
    base: &str,
    query: String,
    project: Option<String>,
    kind: Option<String>,
    limit: Option<usize>,
    json: bool,
) -> ExitCode {
    let d = Daemon::from_env(base);
    let mut url = format!("/v1/search?q={}", encode(&query));
    if let Some(p) = &project {
        url.push_str(&format!("&project={}", encode(p)));
    }
    if let Some(k) = &kind {
        url.push_str(&format!("&kind={}", encode(k)));
    }
    if let Some(l) = limit {
        url.push_str(&format!("&limit={l}"));
    }
    let r: SearchResponse = match d.get(&url).await {
        Ok(r) => r,
        Err(e) => return report(e, base),
    };
    if json {
        json_out(&r);
        return ExitCode::SUCCESS;
    }
    if r.groups.is_empty() {
        println!("Ничего не найдено.");
    }
    for g in &r.groups {
        println!("{} — {}", g.name, g.path);
        for h in &g.hits {
            println!("  {}: {}", h.label, h.snippet);
        }
    }
    if r.indexing {
        println!("(индекс ещё строится — результаты могут быть неполными)");
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    #[test]
    fn query_encoding() {
        assert_eq!(
            super::encode("итог a/b"),
            "%D0%B8%D1%82%D0%BE%D0%B3%20a%2Fb"
        );
    }
}
