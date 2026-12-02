//! Skills HTTP API (change add-skills-registry; spec: skills-registry):
//!
//! - `GET /v1/skills[?workspace=<id>]` — installed (and project) skills, broken folders, sources
//! - `POST /v1/skills` — import (`ImportSkills`)
//! - `GET /v1/skills/{name}[?workspace=<id>]` — instructions, files, metadata
//! - `DELETE /v1/skills/{name}` — remove an installed skill

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use lh_proto::ApiError;
use lh_proto::skills::ImportSkills;
use lh_skills::Error;
use serde::Deserialize;

use crate::skills::Skills;

pub fn routes() -> Router<Arc<Skills>> {
    Router::new()
        .route("/v1/skills", get(list).post(import))
        .route("/v1/skills/{name}", get(detail).delete(remove))
}

#[derive(Deserialize)]
struct Scope {
    workspace: Option<String>,
}

pub fn error(e: Error) -> Response {
    let status = match &e {
        Error::Invalid(_) => StatusCode::BAD_REQUEST,
        Error::NotFound(_) => StatusCode::NOT_FOUND,
        Error::Conflict(_) => StatusCode::CONFLICT,
        Error::Git(_) => StatusCode::BAD_GATEWAY,
        Error::Io(m) => {
            tracing::error!("skills: {m}");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    };
    (status, Json(ApiError::new(e.code(), e.to_string()))).into_response()
}

fn reply<T: serde::Serialize>(r: Result<T, Error>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => error(e),
    }
}

async fn list(State(s): State<Arc<Skills>>, Query(q): Query<Scope>) -> Response {
    reply(s.list(q.workspace.as_deref()).await)
}

async fn detail(
    State(s): State<Arc<Skills>>,
    Path(name): Path<String>,
    Query(q): Query<Scope>,
) -> Response {
    reply(s.detail(&name, q.workspace.as_deref()).await)
}

async fn import(State(s): State<Arc<Skills>>, body: Bytes) -> Response {
    let req: ImportSkills = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => return error(Error::Invalid(format!("invalid body: {e}"))),
    };
    match s.import(req).await {
        Ok(r) => (StatusCode::CREATED, Json(r)).into_response(),
        Err(e) => error(e),
    }
}

async fn remove(State(s): State<Arc<Skills>>, Path(name): Path<String>) -> Response {
    reply(s.remove(&name).await)
}
