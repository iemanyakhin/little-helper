//! Reminders HTTP API (spec: reminders):
//!
//! - `POST /v1/reminders {text, when?}` (201), `GET /v1/reminders?status=&limit=`,
//!   `GET /v1/reminders/{id}`, `DELETE /v1/reminders/{id}` (cancel),
//!   `GET /v1/reminders/events` (SSE `reminder`, each delivered reminder)
//! - `GET|PUT /v1/goals/{id}/nudges` (a goal's own tone, frequency and channels)

use std::convert::Infallible;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use futures::Stream;
use lh_proto::ApiError;
use lh_proto::reminders::{GoalNudges, NewReminder, REMINDER};
use serde::Deserialize;
use tokio::sync::broadcast::error::RecvError;

use crate::reminders::{ReminderError, Reminders};

pub fn routes() -> Router<Arc<Reminders>> {
    Router::new()
        .route("/v1/reminders", get(list).post(create))
        .route("/v1/reminders/events", get(events))
        .route("/v1/reminders/{id}", get(get_one).delete(cancel))
        .route("/v1/goals/{id}/nudges", get(goal_get).put(goal_put))
}

impl IntoResponse for ReminderError {
    fn into_response(self) -> Response {
        let status = match &self {
            ReminderError::Invalid(_) => StatusCode::BAD_REQUEST,
            ReminderError::NotFound(_) => StatusCode::NOT_FOUND,
            ReminderError::Conflict(_) => StatusCode::CONFLICT,
            ReminderError::Internal(m) => {
                tracing::error!("reminders: {m}");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, Json(ApiError::new(self.code(), self.to_string()))).into_response()
    }
}

fn reply<T: serde::Serialize>(r: Result<T, ReminderError>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => e.into_response(),
    }
}

fn body<T: serde::de::DeserializeOwned>(b: &Bytes) -> Result<T, ReminderError> {
    serde_json::from_slice(b).map_err(|e| ReminderError::Invalid(format!("invalid body: {e}")))
}

#[derive(Deserialize)]
struct ListQuery {
    status: Option<String>,
    limit: Option<usize>,
}

async fn list(
    State(s): State<Arc<Reminders>>,
    q: Result<Query<ListQuery>, axum::extract::rejection::QueryRejection>,
) -> Response {
    let Query(q) = match q {
        Ok(q) => q,
        Err(e) => return ReminderError::Invalid(format!("bad query: {e}")).into_response(),
    };
    reply(s.list(q.status.as_deref(), q.limit).await)
}

async fn create(State(s): State<Arc<Reminders>>, b: Bytes) -> Response {
    let req: NewReminder = match body(&b) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    match s.add(req).await {
        Ok(r) => (StatusCode::CREATED, Json(r)).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn get_one(State(s): State<Arc<Reminders>>, Path(id): Path<String>) -> Response {
    reply(s.get(&id).await)
}

async fn cancel(State(s): State<Arc<Reminders>>, Path(id): Path<String>) -> Response {
    reply(s.cancel(&id).await)
}

async fn goal_get(State(s): State<Arc<Reminders>>, Path(id): Path<String>) -> Response {
    reply(s.goal_nudges(&id).await)
}

async fn goal_put(State(s): State<Arc<Reminders>>, Path(id): Path<String>, b: Bytes) -> Response {
    let g: GoalNudges = match body(&b) {
        Ok(g) => g,
        Err(e) => return e.into_response(),
    };
    reply(s.set_goal_nudges(&id, g).await)
}

async fn events(State(s): State<Arc<Reminders>>) -> impl IntoResponse {
    Sse::new(follow(s)).keep_alive(KeepAlive::new().interval(crate::api::KEEP_ALIVE))
}

/// Delivered reminders from now on.
fn follow(r: Arc<Reminders>) -> impl Stream<Item = Result<SseEvent, Infallible>> {
    let rx = r.subscribe();
    futures::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    let data = serde_json::to_string(&ev).expect("json");
                    return Some((Ok(SseEvent::default().event(REMINDER).data(data)), rx));
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return None,
            }
        }
    })
}
