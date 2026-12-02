//! Code tasks HTTP API (change add-codex-executor; spec: codex-executor):
//!
//! - `POST /v1/code/jobs` — start (`NewCodeJob`), 201
//! - `GET /v1/code/jobs` — jobs, newest first
//! - `GET /v1/code/jobs/{id}?after=<seq>` — a job with the events after `seq`
//! - `POST /v1/code/jobs/{id}/approvals/{approval}` — `{decision}`
//! - `POST /v1/code/jobs/{id}/stop` — interrupt

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use lh_proto::ApiError;
use lh_proto::code::{CodeDecision, NewCodeJob};
use serde::Deserialize;

use crate::codex::{CodeError, Codex};

pub fn routes() -> Router<Arc<Codex>> {
    Router::new()
        .route("/v1/code/jobs", get(list).post(start))
        .route("/v1/code/jobs/{id}", get(job))
        .route("/v1/code/jobs/{id}/approvals/{approval}", post(decide))
        .route("/v1/code/jobs/{id}/stop", post(stop))
}

fn error(e: CodeError) -> Response {
    let status = match &e {
        CodeError::Invalid(_) => StatusCode::BAD_REQUEST,
        CodeError::NotFound(_) => StatusCode::NOT_FOUND,
        CodeError::Conflict(_) => StatusCode::CONFLICT,
        CodeError::Unavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
    };
    (status, Json(ApiError::new(e.code(), e.to_string()))).into_response()
}

fn reply<T: serde::Serialize>(r: Result<T, CodeError>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => error(e),
    }
}

#[derive(Deserialize)]
struct After {
    after: Option<u64>,
}

async fn list(State(c): State<Arc<Codex>>) -> Response {
    Json(c.list()).into_response()
}

async fn start(State(c): State<Arc<Codex>>, body: Bytes) -> Response {
    let req: NewCodeJob = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => return error(CodeError::Invalid(format!("invalid body: {e}"))),
    };
    match c.start(req).await {
        Ok(j) => (StatusCode::CREATED, Json(j)).into_response(),
        Err(e) => error(e),
    }
}

async fn job(
    State(c): State<Arc<Codex>>,
    Path(id): Path<String>,
    Query(q): Query<After>,
) -> Response {
    reply(c.get(&id, q.after.unwrap_or(0)))
}

async fn decide(
    State(c): State<Arc<Codex>>,
    Path((id, approval)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    let d: CodeDecision = match serde_json::from_slice(&body) {
        Ok(d) => d,
        Err(e) => return error(CodeError::Invalid(format!("invalid body: {e}"))),
    };
    reply(c.decide(&id, &approval, &d.decision))
}

async fn stop(State(c): State<Arc<Codex>>, Path(id): Path<String>) -> Response {
    reply(c.stop(&id))
}
