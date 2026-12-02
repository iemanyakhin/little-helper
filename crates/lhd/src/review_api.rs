//! Weekly review HTTP API (spec: weekly-review):
//!
//! - `POST /v1/reviews {fresh?}` (start or continue; 201 when new), `GET /v1/reviews?status=&limit=`,
//!   `GET /v1/reviews/current`, `GET /v1/reviews/{id}`, `GET /v1/reviews/events` (SSE
//!   `review_ready`)
//! - `POST /v1/reviews/{id}/proposals/{pid}/accept {title?, date?}`,
//!   `POST /v1/reviews/{id}/proposals/{pid}/skip`, `POST /v1/reviews/{id}/steps/{step}/done`,
//!   `POST /v1/reviews/{id}/complete`

use std::convert::Infallible;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures::Stream;
use lh_proto::ApiError;
use lh_proto::review::{AcceptProposal, NewReview, REVIEW_READY};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use tokio::sync::broadcast::error::RecvError;

use crate::review::{ReviewError, Reviews};

pub fn routes() -> Router<Arc<Reviews>> {
    Router::new()
        .route("/v1/reviews", get(list).post(start))
        .route("/v1/reviews/current", get(current))
        .route("/v1/reviews/events", get(events))
        .route("/v1/reviews/{id}", get(get_one))
        .route("/v1/reviews/{id}/proposals/{pid}/accept", post(accept))
        .route("/v1/reviews/{id}/proposals/{pid}/skip", post(skip))
        .route("/v1/reviews/{id}/steps/{step}/done", post(step_done))
        .route("/v1/reviews/{id}/complete", post(complete))
}

impl IntoResponse for ReviewError {
    fn into_response(self) -> Response {
        let status = match &self {
            ReviewError::Invalid(_) => StatusCode::BAD_REQUEST,
            ReviewError::NotFound(_) => StatusCode::NOT_FOUND,
            ReviewError::Conflict(_) | ReviewError::ModuleDisabled => StatusCode::CONFLICT,
            ReviewError::Internal(m) => {
                tracing::error!("review: {m}");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, Json(ApiError::new(self.code(), self.to_string()))).into_response()
    }
}

fn reply<T: serde::Serialize>(r: Result<T, ReviewError>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => e.into_response(),
    }
}

/// An optional JSON body: empty means the default.
fn body<T: DeserializeOwned + Default>(b: &Bytes) -> Result<T, ReviewError> {
    if b.iter().all(u8::is_ascii_whitespace) {
        return Ok(T::default());
    }
    serde_json::from_slice(b).map_err(|e| ReviewError::Invalid(format!("invalid body: {e}")))
}

#[derive(Deserialize)]
struct ListQuery {
    status: Option<String>,
    limit: Option<usize>,
}

async fn list(
    State(s): State<Arc<Reviews>>,
    q: Result<Query<ListQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let Query(q) = match q {
        Ok(q) => q,
        Err(e) => return ReviewError::Invalid(format!("bad query: {e}")).into_response(),
    };
    reply(s.list(q.status.as_deref(), q.limit).await)
}

async fn start(State(s): State<Arc<Reviews>>, b: Bytes) -> Response {
    let req: NewReview = match body(&b) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    match s.start(req, "manual").await {
        Ok((r, true)) => (StatusCode::CREATED, Json(r)).into_response(),
        Ok((r, false)) => Json(r).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn current(State(s): State<Arc<Reviews>>) -> Response {
    reply(s.current().await.and_then(|r| {
        r.ok_or_else(|| {
            ReviewError::NotFound("no open review; start one with POST /v1/reviews".into())
        })
    }))
}

async fn get_one(State(s): State<Arc<Reviews>>, Path(id): Path<String>) -> Response {
    reply(s.get(&id).await)
}

async fn accept(
    State(s): State<Arc<Reviews>>,
    Path((id, pid)): Path<(String, String)>,
    b: Bytes,
) -> Response {
    let req: AcceptProposal = match body(&b) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    reply(s.accept(&id, &pid, req).await)
}

async fn skip(State(s): State<Arc<Reviews>>, Path((id, pid)): Path<(String, String)>) -> Response {
    reply(s.skip(&id, &pid).await)
}

async fn step_done(
    State(s): State<Arc<Reviews>>,
    Path((id, step)): Path<(String, String)>,
) -> Response {
    reply(s.step_done(&id, &step).await)
}

async fn complete(State(s): State<Arc<Reviews>>, Path(id): Path<String>) -> Response {
    reply(s.complete(&id).await)
}

async fn events(State(s): State<Arc<Reviews>>) -> impl IntoResponse {
    Sse::new(follow(s)).keep_alive(KeepAlive::new().interval(crate::api::KEEP_ALIVE))
}

/// `review_ready` events from now on.
fn follow(r: Arc<Reviews>) -> impl Stream<Item = Result<SseEvent, Infallible>> {
    let rx = r.subscribe();
    futures::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    let data = serde_json::to_string(&ev).expect("json");
                    return Some((Ok(SseEvent::default().event(REVIEW_READY).data(data)), rx));
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return None,
            }
        }
    })
}
