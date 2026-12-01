//! Inbox HTTP API (spec: tasks-capture "Inbox API", "Inbox change events"):
//!
//! - `POST /v1/inbox` (text, source, base64 attachments), `GET /v1/inbox?status=`
//! - `GET|PATCH|DELETE /v1/inbox/{id}`
//! - `GET /v1/inbox/events` (SSE `inbox_changed`)

use std::convert::Infallible;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use base64::Engine;
use futures::Stream;
use lh_proto::{ApiError, INBOX_CHANGED, InboxDeleted, InboxList, InboxPatch, NewInboxItem};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tokio::sync::broadcast::error::RecvError;

use crate::inbox::{CLIENT_CHANNELS, Capture, Inbox, InboxError, MAX_ATTACHMENT_BYTES};

/// Body limit of `POST /v1/inbox`: base64 of the attachment limit plus room for the text.
pub const BODY_LIMIT: usize = MAX_ATTACHMENT_BYTES / 3 * 4 + 4 * 1024 * 1024;

pub fn routes() -> Router<Arc<Inbox>> {
    Router::new()
        .route(
            "/v1/inbox",
            get(list)
                .post(create)
                .layer(DefaultBodyLimit::max(BODY_LIMIT)),
        )
        .route("/v1/inbox/events", get(events))
        .route("/v1/inbox/{id}", get(get_one).patch(update).delete(delete))
}

fn error(status: StatusCode, code: &str, message: impl Into<String>) -> Response {
    (status, Json(ApiError::new(code, message))).into_response()
}

impl IntoResponse for InboxError {
    fn into_response(self) -> Response {
        match &self {
            InboxError::Invalid(m) => error(StatusCode::BAD_REQUEST, "invalid_request", m),
            InboxError::NotFound(_) => error(StatusCode::NOT_FOUND, "not_found", self.to_string()),
            InboxError::Internal(m) => {
                tracing::error!("inbox: {m}");
                error(StatusCode::INTERNAL_SERVER_ERROR, "internal", m)
            }
        }
    }
}

fn body<T: DeserializeOwned>(b: &Bytes) -> Result<T, InboxError> {
    serde_json::from_slice(b).map_err(|e| InboxError::Invalid(format!("invalid body: {e}")))
}

async fn create(State(inbox): State<Arc<Inbox>>, b: Bytes) -> Response {
    let req: NewInboxItem = match body(&b) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    let (channel, reference) = match req.source {
        Some(s) => (s.channel, s.reference),
        None => ("api".to_string(), None),
    };
    if !CLIENT_CHANNELS.contains(&channel.as_str()) {
        return InboxError::Invalid(format!(
            "source channel `{channel}` cannot be set by a client; use one of: {}",
            CLIENT_CHANNELS.join(", ")
        ))
        .into_response();
    }
    let mut attachments = Vec::with_capacity(req.attachments.len());
    for a in req.attachments {
        match base64::engine::general_purpose::STANDARD.decode(a.data_base64.as_bytes()) {
            Ok(bytes) => attachments.push((a.name, bytes)),
            Err(e) => {
                return InboxError::Invalid(format!(
                    "attachment `{}`: `data_base64` is not valid base64: {e}",
                    a.name
                ))
                .into_response();
            }
        }
    }
    let c = Capture {
        text: req.text,
        channel,
        reference,
        attachments,
    };
    match inbox.capture(c).await {
        Ok(item) => (StatusCode::CREATED, Json(item)).into_response(),
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize, Default)]
struct ListQuery {
    status: Option<String>,
}

async fn list(
    State(inbox): State<Arc<Inbox>>,
    q: Result<Query<ListQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let q = match q {
        Ok(Query(q)) => q,
        Err(e) => return error(StatusCode::BAD_REQUEST, "invalid_request", e.body_text()),
    };
    let status = q.status.as_deref().unwrap_or("inbox");
    match inbox.list(Some(status)).await {
        Ok(items) => Json(InboxList { items }).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn get_one(State(inbox): State<Arc<Inbox>>, Path(id): Path<String>) -> Response {
    match inbox.get(&id).await {
        Ok(item) => Json(item).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn update(State(inbox): State<Arc<Inbox>>, Path(id): Path<String>, b: Bytes) -> Response {
    let p: InboxPatch = match body(&b) {
        Ok(p) => p,
        Err(e) => return e.into_response(),
    };
    match inbox.update(&id, p).await {
        Ok(item) => Json(item).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn delete(State(inbox): State<Arc<Inbox>>, Path(id): Path<String>) -> Response {
    match inbox.delete(&id).await {
        Ok(()) => Json(InboxDeleted { id }).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn events(State(inbox): State<Arc<Inbox>>) -> impl IntoResponse {
    Sse::new(follow(inbox)).keep_alive(KeepAlive::new().interval(crate::api::KEEP_ALIVE))
}

/// `inbox_changed` events from now on (no resume: clients re-read the list after reconnecting).
fn follow(inbox: Arc<Inbox>) -> impl Stream<Item = Result<SseEvent, Infallible>> {
    let rx = inbox.subscribe();
    futures::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    let data = serde_json::to_string(&ev).expect("json");
                    let e = SseEvent::default().event(INBOX_CHANGED).data(data);
                    return Some((Ok(e), rx));
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return None,
            }
        }
    })
}
