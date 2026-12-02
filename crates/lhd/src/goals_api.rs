//! Goals HTTP API (spec: goals):
//!
//! - `GET|POST /v1/goals`, `GET|PATCH|DELETE /v1/goals/{id}`, `GET /v1/goals/events` (SSE
//!   `goals_changed`)
//! - `POST /v1/goals/{id}/key-results`, `PATCH|DELETE /v1/goals/{id}/key-results/{kr}`
//! - `POST /v1/goals/{id}/checkins`, `POST /v1/goals/{id}/analyze`,
//!   `POST /v1/goals/{id}/analyses/{aid}/accept|reject` (`aid` = `latest` for the pending one),
//!   `POST /v1/goals/{id}/reflections`

use std::convert::Infallible;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, RawQuery, State};
use axum::http::StatusCode;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch as patch_route, post};
use axum::{Json, Router};
use futures::Stream;
use lh_proto::goals::{
    AcceptAnalysis, AnalyzeRequest, GOALS_CHANGED, GoalPatch, KeyResultPatch, NewCheckIn, NewGoal,
    NewKeyResult, NewReflection,
};
use lh_proto::{ApiError, Deleted};
use serde::de::DeserializeOwned;
use tokio::sync::broadcast::error::RecvError;

use crate::goals::{Goals, GoalsError};

pub fn routes() -> Router<Arc<Goals>> {
    Router::new()
        .route("/v1/goals", get(list).post(create))
        .route("/v1/goals/events", get(events))
        .route("/v1/goals/{id}", get(get_one).patch(patch).delete(delete))
        .route("/v1/goals/{id}/key-results", post(add_kr))
        .route(
            "/v1/goals/{id}/key-results/{kr}",
            patch_route(patch_kr).delete(delete_kr),
        )
        .route("/v1/goals/{id}/checkins", post(checkin))
        .route("/v1/goals/{id}/analyze", post(analyze))
        .route("/v1/goals/{id}/analyses/{aid}/accept", post(accept))
        .route("/v1/goals/{id}/analyses/{aid}/reject", post(reject))
        .route("/v1/goals/{id}/reflections", post(reflect))
}

impl IntoResponse for GoalsError {
    fn into_response(self) -> Response {
        let status = match &self {
            GoalsError::Invalid(_) => StatusCode::BAD_REQUEST,
            GoalsError::NotFound(_) => StatusCode::NOT_FOUND,
            GoalsError::Conflict(_) | GoalsError::ModuleDisabled | GoalsError::NoModel => {
                StatusCode::CONFLICT
            }
            GoalsError::Model(_) => StatusCode::BAD_GATEWAY,
            GoalsError::Internal(m) => {
                tracing::error!("goals: {m}");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, Json(ApiError::new(self.code(), self.to_string()))).into_response()
    }
}

/// An empty body counts as `{}`.
fn body<T: DeserializeOwned + Default>(b: &Bytes) -> Result<T, GoalsError> {
    if b.iter().all(u8::is_ascii_whitespace) {
        return Ok(T::default());
    }
    serde_json::from_slice(b).map_err(|e| GoalsError::Invalid(format!("invalid body: {e}")))
}

fn reply<T: serde::Serialize>(r: Result<T, GoalsError>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => e.into_response(),
    }
}

fn aid(a: &str) -> Option<&str> {
    (a != "latest").then_some(a)
}

async fn list(State(g): State<Arc<Goals>>, RawQuery(q): RawQuery) -> Response {
    let status = url::form_urlencoded::parse(q.as_deref().unwrap_or("").as_bytes())
        .find(|(k, _)| k == "status")
        .map(|(_, v)| v.into_owned())
        .unwrap_or_else(|| "active".into());
    reply(g.list(&status).await)
}

async fn create(State(g): State<Arc<Goals>>, b: Bytes) -> Response {
    let req: NewGoal = match body(&b) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    match g.create(req).await {
        Ok(d) => (StatusCode::CREATED, Json(d)).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn get_one(State(g): State<Arc<Goals>>, Path(id): Path<String>) -> Response {
    reply(g.detail(&id).await)
}

async fn patch(State(g): State<Arc<Goals>>, Path(id): Path<String>, b: Bytes) -> Response {
    match body::<GoalPatch>(&b) {
        Ok(p) => reply(g.patch(&id, p).await),
        Err(e) => e.into_response(),
    }
}

async fn delete(State(g): State<Arc<Goals>>, Path(id): Path<String>) -> Response {
    reply(g.delete(&id).await.map(|()| Deleted { id }))
}

async fn add_kr(State(g): State<Arc<Goals>>, Path(id): Path<String>, b: Bytes) -> Response {
    match body::<NewKeyResult>(&b) {
        Ok(k) => reply(g.add_key_result(&id, k).await),
        Err(e) => e.into_response(),
    }
}

async fn patch_kr(
    State(g): State<Arc<Goals>>,
    Path((id, kr)): Path<(String, String)>,
    b: Bytes,
) -> Response {
    match body::<KeyResultPatch>(&b) {
        Ok(p) => reply(g.patch_key_result(&id, &kr, p).await),
        Err(e) => e.into_response(),
    }
}

async fn delete_kr(
    State(g): State<Arc<Goals>>,
    Path((id, kr)): Path<(String, String)>,
) -> Response {
    reply(g.delete_key_result(&id, &kr).await)
}

async fn checkin(State(g): State<Arc<Goals>>, Path(id): Path<String>, b: Bytes) -> Response {
    match body::<NewCheckIn>(&b) {
        Ok(r) => reply(g.checkin(&id, r).await),
        Err(e) => e.into_response(),
    }
}

async fn analyze(State(g): State<Arc<Goals>>, Path(id): Path<String>, b: Bytes) -> Response {
    match body::<AnalyzeRequest>(&b) {
        Ok(r) => reply(g.analyze(&id, r).await),
        Err(e) => e.into_response(),
    }
}

async fn accept(
    State(g): State<Arc<Goals>>,
    Path((id, a)): Path<(String, String)>,
    b: Bytes,
) -> Response {
    match body::<AcceptAnalysis>(&b) {
        Ok(r) => reply(g.accept(&id, aid(&a), r).await),
        Err(e) => e.into_response(),
    }
}

async fn reject(State(g): State<Arc<Goals>>, Path((id, a)): Path<(String, String)>) -> Response {
    reply(g.reject(&id, aid(&a)).await)
}

async fn reflect(State(g): State<Arc<Goals>>, Path(id): Path<String>, b: Bytes) -> Response {
    match body::<NewReflection>(&b) {
        Ok(r) => reply(g.reflect(&id, r).await),
        Err(e) => e.into_response(),
    }
}

async fn events(State(g): State<Arc<Goals>>) -> impl IntoResponse {
    Sse::new(follow(g)).keep_alive(KeepAlive::new().interval(crate::api::KEEP_ALIVE))
}

/// `goals_changed` events from now on (clients re-read after reconnecting).
fn follow(g: Arc<Goals>) -> impl Stream<Item = Result<SseEvent, Infallible>> {
    let rx = g.events().subscribe();
    futures::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    let data = serde_json::to_string(&ev).expect("json");
                    let e = SseEvent::default().event(GOALS_CHANGED).data(data);
                    return Some((Ok(e), rx));
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return None,
            }
        }
    })
}
