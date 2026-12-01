//! Memory HTTP API (spec: memory-facts "Memory API and CLI", memory-review "Review queue").
//!
//! - `GET /v1/memory/facts?kind=&text=&history=true&as_of=&entity=`, `POST /v1/memory/facts`
//! - `GET|PATCH /v1/memory/facts/{id}`, `GET /v1/memory/facts/{id}/history`
//! - `POST /v1/memory/facts/{id}/forget|erase|pin|private`
//! - `GET /v1/memory/candidates`, `POST /v1/memory/candidates/{id}/accept|reject`
//! - `POST /v1/memory/reindex` (spec: memory-retrieval)

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use lh_memory::{Filter, NewFact};
use lh_proto::{
    AcceptCandidate, ApiError, CandidateList, CandidateRejected, EditFact, EraseFact, FactErased,
    FactList, NewFactRequest, Reindexed, SetPinned, SetPrivate,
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
        .route("/v1/memory/candidates", get(candidates))
        .route("/v1/memory/candidates/{id}/accept", post(accept))
        .route("/v1/memory/candidates/{id}/reject", post(reject))
        .route("/v1/memory/reindex", post(reindex))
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

async fn get_one(State(t): State<Arc<Threads>>, Path(id): Path<String>) -> Response {
    respond(t.memory().get(&id).await.map(wire))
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
