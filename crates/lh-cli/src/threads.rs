//! `lh threads [--project …] [--archived] [--deleted] [--search …]` and
//! `lh thread rename|move|pin|unpin|archive|unarchive|delete|restore` (spec: cli-chat,
//! "Organizing threads"; change add-chat-organization).

use std::process::ExitCode;

use clap::Args;
use lh_client::{Daemon, Error as Failure};
use lh_proto::workspaces::WorkspaceDetail;
use lh_proto::{NO_PROJECT, THREAD_SOURCE_TELEGRAM, Thread, ThreadPatch, ThreadQuery};

use crate::chat::report;

/// Filters of `lh threads`.
#[derive(Args, Debug, Default)]
pub struct ListArgs {
    /// Only threads of this project (name or id), or `none` for threads without a project.
    #[arg(long)]
    pub project: Option<String>,
    /// The archive instead of the current threads.
    #[arg(long, conflicts_with = "deleted")]
    pub archived: bool,
    /// Deleted threads that can still be restored.
    #[arg(long)]
    pub deleted: bool,
    /// Words to find in titles and messages.
    #[arg(long, short)]
    pub search: Option<String>,
    /// Print JSON.
    #[arg(long)]
    pub json: bool,
}

/// One organization action of `lh thread …`.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Rename(String),
    Move(String),
    Pin(bool),
    Archive(bool),
    Delete,
    Restore,
}

/// Project id for a name or id (`none` stays `none`).
async fn project_id(d: &Daemon, project: &str) -> Result<String, Failure> {
    let p = project.trim();
    if p == NO_PROJECT || p == "-" {
        return Ok(NO_PROJECT.into());
    }
    let w: WorkspaceDetail = d
        .get(&format!("/v1/workspaces/{}", lh_client::encode(p)))
        .await?;
    Ok(w.workspace.id)
}

/// One line of the list: id, pin/source marks, last update, title, project.
pub fn line(t: &Thread, when: &str) -> String {
    let mut marks = String::new();
    if t.pinned {
        marks.push_str("📌 ");
    }
    if t.source.as_deref() == Some(THREAD_SOURCE_TELEGRAM) {
        marks.push_str("[Telegram] ");
    }
    let mut project = t
        .workspace
        .as_deref()
        .map(|w| format!("  [{w}]"))
        .unwrap_or_default();
    // the task project (outcome) the thread is about (composer-context)
    if let Some(p) = t.project.as_deref() {
        project.push_str(&format!("  [проект: {p}]"));
    }
    let snippet = t
        .snippet
        .as_deref()
        .map(|s| format!("\n    {s}"))
        .unwrap_or_default();
    format!(
        "{}  {:<7}  {}  {marks}{}{project}{snippet}",
        t.id,
        t.status.as_str(),
        when,
        t.title.as_deref().unwrap_or("(без названия)"),
    )
}

pub async fn list(base: &str, a: ListArgs) -> ExitCode {
    let d = Daemon::from_env(base);
    let res = async {
        let project = match a.project.as_deref() {
            Some(p) => Some(project_id(&d, p).await?),
            None => None,
        };
        let q = ThreadQuery {
            project,
            archived: a.archived,
            deleted: a.deleted,
            q: a.search.clone(),
        };
        d.query_threads(&q).await
    }
    .await;
    match res {
        Ok(l) if a.json => {
            println!("{}", serde_json::to_string_pretty(&l).expect("json"));
            ExitCode::SUCCESS
        }
        Ok(l) if l.is_empty() => {
            println!(
                "{}",
                if a.search.is_some() {
                    "Ничего не нашлось: ищу в названиях и тексте разговоров."
                } else if a.archived {
                    "Архив пуст."
                } else if a.deleted {
                    "Удалённых разговоров нет."
                } else {
                    "no threads yet; start one with: lh chat \"<text>\""
                }
            );
            ExitCode::SUCCESS
        }
        Ok(l) => {
            let tz = crate::localtime::user_zone(&d).await;
            for t in &l {
                println!(
                    "{}",
                    line(t, &crate::localtime::minutes(&t.updated_at, &tz))
                );
            }
            ExitCode::SUCCESS
        }
        Err(f) => report(f, d.base()),
    }
}

pub async fn act(base: &str, id: &str, action: Action) -> ExitCode {
    let d = Daemon::from_env(base);
    let res = async {
        let msg = match &action {
            Action::Delete => {
                let del = d.delete_thread(id).await?;
                let tz = crate::localtime::user_zone(&d).await;
                format!(
                    "Удалён. Вернуть до {}: lh thread restore {}",
                    crate::localtime::minutes(&del.purge_at, &tz),
                    del.id
                )
            }
            Action::Restore => {
                let t = d.restore_thread(id).await?;
                format!("Восстановлен: «{}»", t.title.unwrap_or_default())
            }
            other => {
                let mut p = ThreadPatch::default();
                match other {
                    Action::Rename(t) => p.title = Some(t.clone()),
                    Action::Pin(on) => p.pinned = Some(*on),
                    Action::Archive(on) => p.archived = Some(*on),
                    Action::Move(project) => {
                        let pid = project_id(&d, project).await?;
                        p.workspace_id = Some((pid != NO_PROJECT).then_some(pid));
                    }
                    Action::Delete | Action::Restore => unreachable!(),
                }
                let t = d.organize_thread(id, &p).await?;
                let title = t.title.clone().unwrap_or_default();
                match other {
                    Action::Rename(_) => format!("Переименован: «{title}»"),
                    Action::Pin(true) => format!("Закреплён: «{title}»"),
                    Action::Pin(false) => format!("Откреплён: «{title}»"),
                    Action::Archive(true) => format!("В архиве: «{title}»"),
                    Action::Archive(false) => format!("Вернул из архива: «{title}»"),
                    _ => match &t.workspace {
                        Some(w) => format!("Перемещён в «{w}»"),
                        None => "Теперь без проекта".to_string(),
                    },
                }
            }
        };
        Ok::<_, Failure>(msg)
    }
    .await;
    match res {
        Ok(m) => {
            println!("{m}");
            ExitCode::SUCCESS
        }
        Err(f) => report(f, d.base()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_marks_pinned_and_telegram_threads() {
        let t: Thread = serde_json::from_value(serde_json::json!({
            "id": "t1", "title": "Чат в Телеграме, 2026-12-03", "status": "idle",
            "created_at": "x", "updated_at": "x", "pinned": true, "source": "telegram",
            "workspace": "Сайт", "snippet": "…смета кухни…"
        }))
        .unwrap();
        let l = line(&t, "03.12 10:00");
        assert!(l.contains("📌 [Telegram] Чат в Телеграме"), "{l}");
        assert!(
            l.contains("[Сайт]") && l.ends_with("\n    …смета кухни…"),
            "{l}"
        );
    }
}
