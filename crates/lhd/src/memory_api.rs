//! Memory HTTP API (spec: memory-facts "Memory API and CLI", memory-review "Review queue").
//!
//! - `GET /v1/memory/facts?kind=&text=&history=true&as_of=&entity=`, `POST /v1/memory/facts`
//! - `GET|PATCH /v1/memory/facts/{id}`, `GET /v1/memory/facts/{id}/history`
//! - `POST /v1/memory/facts/{id}/forget|erase|pin|private`
//! - `GET /v1/memory/candidates`, `POST /v1/memory/candidates/{id}/accept|reject`
//! - `POST /v1/memory/reindex` (spec: memory-retrieval)
//! - `POST /v1/memory/privatize-people` (change fix-acceptance-2026-12-03; dry run unless
//!   `apply`)
//! - `GET /v1/memory/search?q=&limit=&history=&external=&client=`, `GET /v1/memory/facts/{id}`
//!   with `external=true`, `POST /v1/memory/candidates`, `GET /v1/mcp`, `GET /v1/mcp/log`
//!   (spec: memory-mcp-server). `external=true` filters private facts here, in the daemon, and
//!   records the call in the MCP access log under `client`.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use lh_memory::search::SearchOptions;
use lh_memory::{Filter, NewFact};
use lh_proto::{
    AcceptCandidate, ApiError, CandidateList, CandidateRejected, EditFact, EraseFact, FactErased,
    FactHit, FactHits, FactList, FactSource, McpAccess, McpLog, McpStatus, NewFactRequest,
    PeopleFactsPrivatized, PrivatizePeople, ProposeCandidate, Reindexed, SetPinned, SetPrivate,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::memory::{MemoryError, parse_kind, wire};
use crate::threads::Threads;

pub fn routes() -> Router<Arc<Threads>> {
    Router::new()
        .route("/v1/memory/facts", get(list).post(add))
        .route("/v1/memory/facts/{id}", get(get_one).patch(edit))
        .route("/v1/memory/facts/{id}/history", get(history))
        .route("/v1/memory/facts/{id}/forget", post(forget))
        .route("/v1/memory/facts/{id}/erase", post(erase))
        .route("/v1/memory/facts/{id}/pin", post(pin))
        .route("/v1/memory/facts/{id}/private", post(private))
        .route("/v1/memory/search", get(search))
        .route("/v1/memory/candidates", get(candidates).post(propose))
        .route("/v1/memory/candidates/{id}/accept", post(accept))
        .route("/v1/memory/candidates/{id}/reject", post(reject))
        .route("/v1/memory/reindex", post(reindex))
        .route("/v1/memory/privatize-people", post(privatize_people))
        .route("/v1/mcp", get(mcp_status))
        .route("/v1/mcp/log", get(mcp_log))
}

/// Default and largest number of search results.
const SEARCH_DEFAULT: usize = 10;
const SEARCH_MAX: usize = 50;

/// Default and largest number of MCP log entries returned.
const LOG_DEFAULT: usize = 100;
const LOG_MAX: usize = 10_000;

/// Who asks: `external=true` for another agent over MCP, named by `client`.
#[derive(Deserialize, Default)]
struct Caller {
    #[serde(default)]
    external: bool,
    client: Option<String>,
}

impl Caller {
    fn client(&self) -> String {
        self.client
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty())
            .unwrap_or("unknown")
            .to_string()
    }
}

/// Record an external call in the MCP access log; a failure is logged, never returned.
async fn record(t: &Threads, caller: &Caller, tool: &str, query: &str, results: usize) {
    if !caller.external {
        return;
    }
    let e = McpAccess {
        time: String::new(),
        client: caller.client(),
        tool: tool.into(),
        query: query.into(),
        results: results as u64,
    };
    if let Err(err) = t.store().call(move |db| db.insert_mcp_access(&e)).await {
        tracing::warn!("cannot record MCP access: {err}");
    }
}

fn bad_query(e: axum::extract::rejection::QueryRejection) -> Response {
    error(StatusCode::BAD_REQUEST, "invalid_request", e.body_text())
}

#[derive(Deserialize, Default)]
struct SearchQuery {
    #[serde(default)]
    q: String,
    limit: Option<usize>,
    #[serde(default)]
    history: bool,
    // not `#[serde(flatten)] Caller`: flattened query fields lose their types
    #[serde(default)]
    external: bool,
    client: Option<String>,
}

async fn search(
    State(t): State<Arc<Threads>>,
    q: Result<Query<SearchQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let q = match q {
        Ok(Query(q)) => q,
        Err(e) => return bad_query(e),
    };
    let caller = Caller {
        external: q.external,
        client: q.client,
    };
    let query = q.q.trim().to_string();
    let limit = q.limit.unwrap_or(SEARCH_DEFAULT).clamp(1, SEARCH_MAX);
    if query.is_empty() {
        // Overview ("what do you know about me?"): pinned first, then newest; no ranking.
        let filter = Filter {
            include_history: q.history,
            ..Filter::default()
        };
        let mut all = match t.memory().list(filter).await {
            Ok(f) => f,
            Err(e) => return e.into_response(),
        };
        all.retain(|f| !(caller.external && f.private));
        all.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then(b.valid_from.cmp(&a.valid_from))
        });
        let facts: Vec<FactHit> = all
            .into_iter()
            .take(limit)
            .map(|f| FactHit {
                current: f.is_current(),
                score: 0.0,
                fact: wire(f),
            })
            .collect();
        record(&t, &caller, "memory_search", "", facts.len()).await;
        return Json(FactHits { facts }).into_response();
    }
    let o = SearchOptions {
        limit,
        include_history: q.history,
        include_private: !caller.external,
    };
    let found = match t.memory().search(&query, o).await {
        Ok(f) => f,
        Err(e) => return e.into_response(),
    };
    let facts: Vec<FactHit> = found
        .into_iter()
        // the store has the last word on privacy
        .filter(|h| !(caller.external && h.fact.private))
        .map(|h| FactHit {
            current: h.fact.is_current(),
            score: (h.score * 10_000.0).round() / 10_000.0,
            fact: wire(h.fact),
        })
        .collect();
    record(&t, &caller, "memory_search", &query, facts.len()).await;
    Json(FactHits { facts }).into_response()
}

async fn propose(
    State(t): State<Arc<Threads>>,
    q: Result<Query<Caller>, axum::extract::rejection::QueryRejection>,
    b: Bytes,
) -> Response {
    let caller = match q {
        Ok(Query(c)) => c,
        Err(e) => return bad_query(e),
    };
    let req: ProposeCandidate = match serde_json::from_slice(&b) {
        Ok(r) => r,
        Err(e) => {
            return MemoryError::Invalid(format!("invalid JSON body: {e}")).into_response();
        }
    };
    // `/remember` in a chat client: a review candidate from a thread (spec: composer-context)
    if let FactSource::Thread { thread_id, .. } = &req.source {
        if let Err(e) = t.get(thread_id).await {
            return e.into_response();
        }
        let r = async {
            let kind = parse_kind(req.kind.as_deref())?;
            t.memory()
                .propose_external(&req.text, kind, req.entities.clone(), req.source.clone())
                .await
        }
        .await;
        return match r {
            Ok(c) => (StatusCode::CREATED, Json(c)).into_response(),
            Err(e) => e.into_response(),
        };
    }
    let FactSource::Mcp { client } = &req.source else {
        return MemoryError::Invalid(
            "`source` must be {\"type\": \"mcp\", \"client\": ...} or {\"type\": \"thread\", \"thread_id\": ..., \"seq\": ...}".into(),
        )
        .into_response();
    };
    let caller = Caller {
        external: true,
        client: caller.client.or(Some(client.clone())),
    };
    if !t.settings().current().mcp.allow_propose {
        record(&t, &caller, "memory_propose", &req.text, 0).await;
        return error(
            StatusCode::FORBIDDEN,
            "forbidden",
            "proposals over MCP are off; enable them with `mcp: {allow_propose: true}` in settings.yaml",
        );
    }
    let r = async {
        let kind = parse_kind(req.kind.as_deref())?;
        t.memory()
            .propose_external(&req.text, kind, req.entities.clone(), req.source.clone())
            .await
    }
    .await;
    record(&t, &caller, "memory_propose", &req.text, r.is_ok() as usize).await;
    match r {
        Ok(c) => (StatusCode::CREATED, Json(c)).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn mcp_status(State(t): State<Arc<Threads>>) -> Response {
    Json(McpStatus {
        allow_propose: t.settings().current().mcp.allow_propose,
    })
    .into_response()
}

#[derive(Deserialize, Default)]
struct LogQuery {
    limit: Option<usize>,
}

async fn mcp_log(
    State(t): State<Arc<Threads>>,
    q: Result<Query<LogQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let limit = match q {
        Ok(Query(q)) => q.limit.unwrap_or(LOG_DEFAULT).clamp(1, LOG_MAX),
        Err(e) => return bad_query(e),
    };
    match t.store().call(move |db| db.list_mcp_access(limit)).await {
        Ok(entries) => Json(McpLog { entries }).into_response(),
        Err(e) => MemoryError::from(e).into_response(),
    }
}

async fn reindex(State(t): State<Arc<Threads>>) -> Response {
    respond(t.memory().reindex().await.map(|facts| Reindexed { facts }))
}

fn error(status: StatusCode, code: &str, message: impl Into<String>) -> Response {
    (status, Json(ApiError::new(code, message))).into_response()
}

impl IntoResponse for MemoryError {
    fn into_response(self) -> Response {
        match self {
            MemoryError::NotFound(m) => error(StatusCode::NOT_FOUND, "not_found", m),
            MemoryError::Invalid(m) => error(StatusCode::BAD_REQUEST, "invalid_request", m),
            MemoryError::Conflict(m) => error(StatusCode::CONFLICT, "conflict", m),
            MemoryError::Internal(m) => {
                tracing::error!("memory error: {m}");
                error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "internal error",
                )
            }
        }
    }
}

/// JSON body with a JSON error; an empty body is the default value.
fn body<T: DeserializeOwned + Default>(b: &Bytes) -> Result<T, MemoryError> {
    if b.iter().all(u8::is_ascii_whitespace) {
        return Ok(T::default());
    }
    serde_json::from_slice(b).map_err(|e| MemoryError::Invalid(format!("invalid JSON body: {e}")))
}

fn respond<T: serde::Serialize>(r: Result<T, MemoryError>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize, Default)]
struct ListQuery {
    kind: Option<String>,
    text: Option<String>,
    #[serde(default)]
    history: bool,
    as_of: Option<String>,
    entity: Option<String>,
    /// `user` or `project:<id>`.
    scope: Option<String>,
}

async fn list(
    State(t): State<Arc<Threads>>,
    q: Result<Query<ListQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let q = match q {
        Ok(Query(q)) => q,
        Err(e) => return error(StatusCode::BAD_REQUEST, "invalid_request", e.body_text()),
    };
    respond(
        async {
            let filter = Filter {
                kind: match q.kind.as_deref() {
                    Some(k) => Some(parse_kind(Some(k))?),
                    None => None,
                },
                text: q.text.filter(|s| !s.trim().is_empty()),
                include_history: q.history,
                as_of: match q.as_of.as_deref().filter(|s| !s.trim().is_empty()) {
                    Some(s) => Some(lh_memory::parse_ts(s)?),
                    None => None,
                },
                entity: q.entity.filter(|s| !s.trim().is_empty()),
                scopes: q
                    .scope
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| vec![s.trim().to_string()]),
            };
            let facts = t.memory().list(filter).await?;
            Ok(FactList {
                facts: facts.into_iter().map(wire).collect(),
            })
        }
        .await,
    )
}

async fn add(State(t): State<Arc<Threads>>, b: Bytes) -> Response {
    let r = async {
        let req: NewFactRequest = body(&b)?;
        let f = NewFact {
            text: req.text,
            kind: parse_kind(req.kind.as_deref())?,
            entities: req.entities,
            private: req.private,
            pinned: req.pinned,
            scope: req
                .scope
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| lh_memory::USER_SCOPE.into()),
            ..NewFact::manual("", lh_memory::Kind::Fact)
        };
        Ok::<_, MemoryError>(wire(t.memory().add(f).await?))
    }
    .await;
    match r {
        Ok(f) => (StatusCode::CREATED, Json(f)).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn get_one(
    State(t): State<Arc<Threads>>,
    Path(id): Path<String>,
    q: Result<Query<Caller>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let caller = match q {
        Ok(Query(c)) => c,
        Err(e) => return bad_query(e),
    };
    let r = match t.memory().get(&id).await {
        // A private fact does not exist for an external caller (spec: memory-mcp-server).
        Ok(f) if caller.external && f.private => {
            Err(MemoryError::NotFound(format!("fact {id} not found")))
        }
        r => r,
    };
    record(&t, &caller, "memory_get", &id, r.is_ok() as usize).await;
    respond(r.map(wire))
}

async fn history(State(t): State<Arc<Threads>>, Path(id): Path<String>) -> Response {
    respond(t.memory().history(&id).await.map(|v| FactList {
        facts: v.into_iter().map(wire).collect(),
    }))
}

async fn edit(State(t): State<Arc<Threads>>, Path(id): Path<String>, b: Bytes) -> Response {
    respond(
        async {
            let req: EditFact = body(&b)?;
            let kind = match req.kind.as_deref() {
                Some(k) => Some(parse_kind(Some(k))?),
                None => None,
            };
            if req.text.is_none() && kind.is_none() && req.entities.is_none() {
                return Err(MemoryError::Invalid(
                    "nothing to change: give `text`, `kind` or `entities`".into(),
                ));
            }
            Ok(wire(
                t.memory().edit(&id, req.text, kind, req.entities).await?,
            ))
        }
        .await,
    )
}

async fn forget(State(t): State<Arc<Threads>>, Path(id): Path<String>) -> Response {
    respond(t.memory().forget(&id).await.map(wire))
}

async fn erase(State(t): State<Arc<Threads>>, Path(id): Path<String>, b: Bytes) -> Response {
    respond(
        async {
            let req: EraseFact = body(&b)?;
            if !req.confirm {
                return Err(MemoryError::Invalid(
                    "erase deletes the fact and its whole history for good; send {\"confirm\": true} to confirm".into(),
                ));
            }
            t.memory().erase(&id).await?;
            Ok(FactErased { erased: id })
        }
        .await,
    )
}

async fn pin(State(t): State<Arc<Threads>>, Path(id): Path<String>, b: Bytes) -> Response {
    respond(
        async {
            let req: SetPinned = body(&b)?;
            Ok(wire(
                t.memory().set_flags(&id, Some(req.pinned), None).await?,
            ))
        }
        .await,
    )
}

async fn private(State(t): State<Arc<Threads>>, Path(id): Path<String>, b: Bytes) -> Response {
    respond(
        async {
            let req: SetPrivate = body(&b)?;
            Ok(wire(
                t.memory().set_flags(&id, None, Some(req.private)).await?,
            ))
        }
        .await,
    )
}

async fn privatize_people(State(t): State<Arc<Threads>>, b: Bytes) -> Response {
    respond(
        async {
            let req: PrivatizePeople = body(&b)?;
            let facts = t.memory().privatize_people(req.apply).await?;
            Ok(PeopleFactsPrivatized {
                facts: facts.into_iter().map(wire).collect(),
                applied: req.apply,
            })
        }
        .await,
    )
}

async fn candidates(State(t): State<Arc<Threads>>) -> Response {
    respond(
        t.memory()
            .candidates()
            .await
            .map(|candidates| CandidateList { candidates }),
    )
}

async fn accept(State(t): State<Arc<Threads>>, Path(id): Path<String>, b: Bytes) -> Response {
    respond(
        async {
            let req: AcceptCandidate = body(&b)?;
            Ok(wire(t.memory().accept(&id, req.text).await?))
        }
        .await,
    )
}

async fn reject(State(t): State<Arc<Threads>>, Path(id): Path<String>) -> Response {
    respond(
        t.memory()
            .reject(&id)
            .await
            .map(|()| CandidateRejected { rejected: id }),
    )
}
