//! Threads HTTP API and SSE stream (specs: threads; design §5, §6).

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures::Stream;
use lh_proto::{
    ApiError, ApprovalResolved, CreateThread, EventList, MessagePosted, PostMessage,
    ResolveApproval, Stopped, TEXT_DELTA, THREADS_CHANGED, TextDelta, ThreadEvent, ThreadList,
    ThreadPatch, ThreadQuery,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;

use crate::threads::{Live, Threads, ThreadsError};

/// SSE keep-alive comment interval.
pub const KEEP_ALIVE: Duration = Duration::from_secs(15);

pub fn routes() -> Router<Arc<Threads>> {
    Router::new()
        .route("/v1/threads", get(list).post(create))
        .route(
            "/v1/threads/{id}",
            get(get_one).patch(patch_one).delete(delete_one),
        )
        .route("/v1/threads/{id}/messages", post(post_message))
        .route("/v1/threads/{id}/events", get(events))
        .route("/v1/threads/{id}/stream", get(stream))
        .route("/v1/threads/{id}/stop", post(stop))
        .route("/v1/threads/{id}/approvals/{call_id}", post(approve))
}

/// Thread organization (feature `thread_organization`): restore and list updates.
pub fn organization_routes() -> Router<Arc<Threads>> {
    Router::new()
        .route("/v1/threads/changes", get(changes))
        .route("/v1/threads/{id}/restore", post(restore))
}

/// The composer (feature `composer`): `/` commands and `@` context.
pub fn composer_routes() -> Router<Arc<Threads>> {
    Router::new()
        .route("/v1/composer/commands", get(composer_commands))
        .route("/v1/composer/context", get(composer_context))
}

fn error(status: StatusCode, code: &str, message: impl Into<String>) -> Response {
    (status, Json(ApiError::new(code, message))).into_response()
}

impl IntoResponse for ThreadsError {
    fn into_response(self) -> Response {
        match &self {
            ThreadsError::NotFound(_)
            | ThreadsError::ApprovalNotFound(_)
            | ThreadsError::GrantNotFound(_) => {
                error(StatusCode::NOT_FOUND, "not_found", self.to_string())
            }
            ThreadsError::InvalidRequest(m) => {
                error(StatusCode::BAD_REQUEST, "invalid_request", m.clone())
            }
            ThreadsError::Forbidden(m) => error(StatusCode::FORBIDDEN, "forbidden", m.clone()),
            ThreadsError::Conflict(code, m) => error(StatusCode::CONFLICT, code, m.clone()),
            ThreadsError::Internal(m) => {
                tracing::error!("internal error: {m}");
                error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "internal",
                    "internal error",
                )
            }
        }
    }
}

/// Parse a JSON body with a JSON error (axum's `Json` rejection is plain text). Empty = default.
fn body<T: DeserializeOwned + Default>(b: &Bytes) -> Result<T, ThreadsError> {
    if b.iter().all(u8::is_ascii_whitespace) {
        return Ok(T::default());
    }
    serde_json::from_slice(b)
        .map_err(|e| ThreadsError::InvalidRequest(format!("invalid JSON body: {e}")))
}

async fn create(State(t): State<Arc<Threads>>, b: Bytes) -> Response {
    let req: CreateThread = match body(&b) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    match t.create(req.title).await {
        Ok(th) => (StatusCode::CREATED, Json(th)).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn list(
    State(t): State<Arc<Threads>>,
    q: Result<Query<ThreadQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let q = match q {
        Ok(Query(q)) => q,
        Err(e) => return error(StatusCode::BAD_REQUEST, "invalid_request", e.body_text()),
    };
    match t.query(q).await {
        Ok(threads) => Json(ThreadList { threads }).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn get_one(State(t): State<Arc<Threads>>, Path(id): Path<String>) -> Response {
    match t.get(&id).await {
        Ok(th) => Json(th).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn post_message(State(t): State<Arc<Threads>>, Path(id): Path<String>, b: Bytes) -> Response {
    let req: PostMessage = match body(&b) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    match t.post(&id, req).await {
        Ok(seq) => (
            StatusCode::ACCEPTED,
            Json(MessagePosted { thread_id: id, seq }),
        )
            .into_response(),
        Err(e) => e.into_response(),
    }
}

async fn patch_one(State(t): State<Arc<Threads>>, Path(id): Path<String>, b: Bytes) -> Response {
    let req: ThreadPatch = match body(&b) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    match t.patch(&id, req).await {
        Ok(th) => Json(th).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn delete_one(State(t): State<Arc<Threads>>, Path(id): Path<String>) -> Response {
    match t.delete(&id).await {
        Ok(d) => Json(d).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn restore(State(t): State<Arc<Threads>>, Path(id): Path<String>) -> Response {
    match t.restore(&id).await {
        Ok(th) => Json(th).into_response(),
        Err(e) => e.into_response(),
    }
}

/// `threads_changed` from now on (no resume: clients re-read the list after reconnecting).
async fn changes(State(t): State<Arc<Threads>>) -> impl IntoResponse {
    let rx = t.subscribe_changes();
    let stream = futures::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(c) => {
                    let data = serde_json::to_string(&c).expect("json");
                    let e = SseEvent::default().event(THREADS_CHANGED).data(data);
                    return Some((Ok::<_, Infallible>(e), rx));
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return None,
            }
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::new().interval(KEEP_ALIVE))
}

async fn composer_commands(State(t): State<Arc<Threads>>) -> Response {
    Json(crate::composer::commands(&t)).into_response()
}

#[derive(Deserialize)]
struct ContextQuery {
    #[serde(default)]
    q: String,
    /// The model the message will go to (private facts are disabled unless it is local).
    model: Option<String>,
    /// The thread being written in (left out of the thread group).
    thread: Option<String>,
}

async fn composer_context(
    State(t): State<Arc<Threads>>,
    q: Result<Query<ContextQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let q = match q {
        Ok(Query(q)) => q,
        Err(e) => return error(StatusCode::BAD_REQUEST, "invalid_request", e.body_text()),
    };
    let model = q
        .model
        .filter(|m| !m.trim().is_empty())
        .or_else(|| t.settings().default_model());
    let local = model.as_deref().is_some_and(|m| t.models().is_local(m));
    match crate::composer::search(&t, &q.q, local, q.thread.as_deref()).await {
        Ok(r) => Json(r).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn stop(State(t): State<Arc<Threads>>, Path(id): Path<String>) -> Response {
    match t.stop(&id).await {
        Ok(stopped) => Json(Stopped { stopped }).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn approve(
    State(t): State<Arc<Threads>>,
    Path((id, call_id)): Path<(String, String)>,
    b: Bytes,
) -> Response {
    let req: ResolveApproval = match serde_json::from_slice(&b) {
        Ok(r) => r,
        Err(e) => {
            return error(
                StatusCode::BAD_REQUEST,
                "invalid_request",
                format!(
                    "invalid body: {e}; expected {{\"decision\": \"allow\" | \"deny\" | \"allow_thread\"}}"
                ),
            );
        }
    };
    match t.approve(&id, &call_id, req.decision).await {
        Ok(()) => Json(ApprovalResolved {
            call_id,
            decision: req.decision,
        })
        .into_response(),
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
struct After {
    after: Option<u64>,
}

async fn events(
    State(t): State<Arc<Threads>>,
    Path(id): Path<String>,
    q: Result<Query<After>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let after = match q {
        Ok(Query(a)) => a.after.unwrap_or(0),
        Err(e) => return error(StatusCode::BAD_REQUEST, "invalid_request", e.body_text()),
    };
    match t.events_after(&id, after).await {
        Ok(events) => Json(EventList { events }).into_response(),
        Err(e) => e.into_response(),
    }
}

fn committed(e: &ThreadEvent) -> SseEvent {
    SseEvent::default()
        .event(e.kind.type_name())
        .id(e.seq.to_string())
        .data(serde_json::to_string(e).expect("event json"))
}

fn delta(turn_id: String, text: String) -> SseEvent {
    SseEvent::default()
        .event(TEXT_DELTA)
        .data(serde_json::to_string(&TextDelta { turn_id, text }).expect("delta json"))
}

async fn stream(
    State(t): State<Arc<Threads>>,
    Path(id): Path<String>,
    q: Result<Query<After>, axum::extract::rejection::QueryRejection>,
    headers: HeaderMap,
) -> Response {
    let query_after = match q {
        Ok(Query(a)) => a.after,
        Err(e) => return error(StatusCode::BAD_REQUEST, "invalid_request", e.body_text()),
    };
    // `Last-Event-ID` (sent by EventSource on reconnect) stands in for `after`.
    let after = query_after
        .or_else(|| {
            headers
                .get("last-event-id")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.trim().parse().ok())
        })
        .unwrap_or(0);
    if let Err(e) = t.get(&id).await {
        return e.into_response();
    }
    Sse::new(follow(t, id, after))
        .keep_alive(KeepAlive::new().interval(KEEP_ALIVE))
        .into_response()
}

/// Committed backlog after `after`, then live events, de-duplicated by seq (design §5):
/// subscribe first, then read the journal, then skip live events with seq ≤ last sent.
///
/// The subscription is made before the response is returned, so a client that has the response
/// headers sees every later delta (add-memory-ui: create → follow → send streams the first
/// answer of a new thread).
fn follow(
    t: Arc<Threads>,
    id: String,
    after: u64,
) -> impl Stream<Item = Result<SseEvent, Infallible>> {
    let (tx, rx) = mpsc::channel::<SseEvent>(64);
    let runner = t.runner(&id);
    let mut live = runner.subscribe();
    tokio::spawn(async move {
        let _runner = runner;
        let mut last = after;
        macro_rules! backlog {
            () => {
                match t.events_after(&id, last).await {
                    Ok(evs) => {
                        for e in evs {
                            last = e.seq;
                            if tx.send(committed(&e)).await.is_err() {
                                return;
                            }
                        }
                    }
                    Err(e) => {
                        tracing::error!(thread = %id, "stream backlog: {e}");
                        return;
                    }
                }
            };
        }
        backlog!();
        loop {
            let next = tokio::select! {
                _ = tx.closed() => return, // client went away
                n = live.recv() => n,
            };
            match next {
                Ok(Live::Committed(e)) => {
                    if e.seq <= last {
                        continue;
                    }
                    if e.seq > last + 1 {
                        backlog!(); // should not happen; never leave a gap
                        continue;
                    }
                    last = e.seq;
                    if tx.send(committed(&e)).await.is_err() {
                        return;
                    }
                }
                Ok(Live::Delta { turn_id, text }) => {
                    if tx.send(delta(turn_id, text)).await.is_err() {
                        return;
                    }
                }
                Err(RecvError::Lagged(n)) => {
                    tracing::warn!(thread = %id, skipped = n, "stream subscriber lagged; re-reading journal");
                    backlog!();
                }
                Err(RecvError::Closed) => return,
            }
        }
    });
    futures::stream::unfold(
        rx,
        |mut rx| async move { rx.recv().await.map(|e| (Ok(e), rx)) },
    )
}
