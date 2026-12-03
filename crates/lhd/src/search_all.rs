//! Unified search (change unified-command-search): `GET /v1/search/all?q=&limit=`.
//!
//! One query over people (names and aliases, with the people resolver's matching: «Иван» finds
//! «Иван Петров»), current memory facts, conversation titles, open tasks, active outcomes,
//! goals, workspace projects and indexed documents. Everything but documents matches by word
//! starts only ([`lh_memory::people::text_match`]): no subsequence matching, so a query never
//! finds something that merely contains its letters in order. Tasks, outcomes and goals are
//! searched only while the productivity module is on.

use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use lh_memory::Filter;
use lh_memory::people::{name_contains, text_match};
use lh_proto::ApiError;
use lh_proto::search::{SearchAll, SearchAllGroup, SearchAllItem};
use serde::Deserialize;

use crate::files::Files;
use crate::threads::Threads;

/// Items per group when the client asks for none.
pub const DEFAULT_LIMIT: usize = 5;
/// Largest `limit`.
pub const MAX_LIMIT: usize = 50;
/// Characters of a document snippet in the subtitle.
const SNIPPET_CHARS: usize = 90;

#[derive(Clone)]
pub struct SearchAllState {
    pub threads: Arc<Threads>,
    pub files: Arc<Files>,
}

pub fn routes() -> Router<SearchAllState> {
    Router::new().route("/v1/search/all", get(search_all))
}

#[derive(Deserialize)]
struct Params {
    #[serde(default)]
    q: String,
    limit: Option<usize>,
}

async fn search_all(State(s): State<SearchAllState>, Query(p): Query<Params>) -> Response {
    if p.q.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(ApiError::new("invalid_request", "empty query")),
        )
            .into_response();
    }
    let limit = p.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT);
    match search(&s.threads, Some(&s.files), &p.q, limit).await {
        Ok(r) => Json(r).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ApiError::new("internal", e)),
        )
            .into_response(),
    }
}

/// Collects scored candidates of one group.
struct Group {
    id: &'static str,
    title: &'static str,
    found: Vec<(u8, SearchAllItem)>,
}

impl Group {
    fn new(id: &'static str, title: &'static str) -> Group {
        Group {
            id,
            title,
            found: Vec::new(),
        }
    }

    fn push(&mut self, score: Option<u8>, item: SearchAllItem) {
        if let Some(s) = score {
            self.found.push((s, item));
        }
    }

    /// Best first (stable: equal scores keep the source order), cut to `limit`.
    fn finish(mut self, limit: usize) -> Option<SearchAllGroup> {
        if self.found.is_empty() {
            return None;
        }
        self.found.sort_by_key(|f| std::cmp::Reverse(f.0));
        let total = self.found.len();
        Some(SearchAllGroup {
            id: self.id.into(),
            title: self.title.into(),
            items: self.found.into_iter().take(limit).map(|(_, i)| i).collect(),
            total,
        })
    }
}

fn item(kind: &str, id: &str, title: &str, subtitle: Option<String>) -> SearchAllItem {
    SearchAllItem {
        kind: kind.into(),
        id: id.into(),
        title: title.into(),
        subtitle,
        private: false,
    }
}

fn task_status(s: &str) -> Option<&'static str> {
    Some(match s {
        "next" => "Следующее действие",
        "waiting" => "Жду от других",
        "someday" => "Когда-нибудь",
        _ => return None,
    })
}

fn cut(s: &str, n: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > n {
        s.chars().take(n - 1).collect::<String>() + "…"
    } else {
        s
    }
}

/// The search itself (`files` absent: no document group).
pub async fn search(
    t: &Threads,
    files: Option<&Files>,
    q: &str,
    limit: usize,
) -> Result<SearchAll, String> {
    let q = q.trim();
    let mut groups = Vec::new();

    // people: the resolver's «part of a name» matching, or word starts of a name or alias
    let mut people = Group::new("people", "Люди");
    if let Some(p) = t.sources().and_then(|s| s.people.clone())
        && let Ok(list) = p.list(Some("all"), None).await
    {
        for s in list.people {
            let score = std::iter::once(&s.name)
                .chain(s.aliases.iter())
                .filter_map(|n| text_match(n, q).or(name_contains(n, q).then_some(2)))
                .max();
            let sub = if s.aliases.is_empty() {
                None
            } else {
                Some(s.aliases.join(", "))
            };
            let mut it = item("person", &s.id, &s.name, sub);
            it.private = s.private;
            people.push(score, it);
        }
    }
    groups.push(people);

    let mut facts = Group::new("facts", "Память");
    let all = t
        .memory()
        .list(Filter::default())
        .await
        .map_err(|e| e.to_string())?;
    for f in all.into_iter().filter(|f| f.is_current()) {
        let mut it = item("fact", &f.id, &f.text, None);
        it.private = f.private;
        facts.push(text_match(&f.text, q), it);
    }
    groups.push(facts);

    let mut threads = Group::new("threads", "Разговоры");
    for th in t.list().await.map_err(|e| e.to_string())? {
        let Some(title) = th.title.as_deref() else {
            continue;
        };
        threads.push(
            text_match(title, q),
            item("thread", &th.id, title, th.project.clone()),
        );
    }
    groups.push(threads);

    let prod = t.active_modules().allows(crate::composer::MODULE, None);
    let (tasks, outcomes, goals, workspaces) = t
        .store()
        .call(move |db| {
            Ok((
                if prod { db.list_tasks(None)? } else { vec![] },
                if prod {
                    db.list_projects(Some("active"))?
                } else {
                    vec![]
                },
                if prod {
                    db.list_goals(Some("active"))?
                } else {
                    vec![]
                },
                db.list_workspaces()?,
            ))
        })
        .await
        .map_err(|e| e.to_string())?;
    let mut g = Group::new("tasks", "Дела");
    for it in tasks.iter().rev() {
        if let Some(st) = task_status(&it.status) {
            g.push(
                text_match(&it.title, q),
                item("task", &it.id, &it.title, Some(st.into())),
            );
        }
    }
    groups.push(g);
    let mut g = Group::new("projects", "Результаты");
    for p in &outcomes {
        g.push(
            text_match(&p.outcome, q),
            item("project", &p.id, &p.outcome, None),
        );
    }
    groups.push(g);
    let mut g = Group::new("goals", "Цели");
    for goal in &goals {
        g.push(
            text_match(&goal.title, q),
            item("goal", &goal.id, &goal.title, None),
        );
    }
    groups.push(g);
    let mut g = Group::new("workspaces", "Проекты");
    for w in &workspaces {
        g.push(
            text_match(&w.name, q),
            item("workspace", &w.id, &w.name, Some(w.path.clone())),
        );
    }
    groups.push(g);

    let mut out: Vec<SearchAllGroup> = groups.into_iter().filter_map(|g| g.finish(limit)).collect();

    // documents: the file index's own word search (absent or off: no group)
    if let Some(f) = files
        && let Ok(r) = f.search(q, None, vec![], None, limit).await
        && !r.groups.is_empty()
    {
        let total = r.groups.len();
        out.push(SearchAllGroup {
            id: "documents".into(),
            title: "Документы".into(),
            items: r
                .groups
                .into_iter()
                .take(limit)
                .map(|d| {
                    let sub = d.hits.first().map(|h| cut(&h.snippet, SNIPPET_CHARS));
                    item("document", &d.path, &d.name, sub)
                })
                .collect(),
            total,
        });
    }
    Ok(SearchAll {
        query: q.to_string(),
        groups: out,
    })
}
