//! `GET /v1/undo`, `POST /v1/undo/{id}`, project grants (change undoable-actions; feature
//! `undo`).

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use lh_proto::{ProjectGrants, UndoList};
use serde::Deserialize;

use crate::threads::Threads;

pub fn routes() -> Router<Arc<Threads>> {
    Router::new()
        .route("/v1/undo", get(list))
        .route("/v1/undo/{id}", post(undo))
        .route("/v1/workspaces/{id}/grants", get(grants))
        .route("/v1/workspaces/{id}/grants/{tool}", delete(revoke))
}

#[derive(Deserialize)]
struct ListQuery {
    thread_id: Option<String>,
}

async fn list(State(t): State<Arc<Threads>>, Query(q): Query<ListQuery>) -> Response {
    match t.undo_list(q.thread_id).await {
        Ok(entries) => Json(UndoList { entries }).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn undo(State(t): State<Arc<Threads>>, Path(id): Path<String>) -> Response {
    match t.undo(&id).await {
        Ok(e) => Json(e).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn grants(State(t): State<Arc<Threads>>, Path(id): Path<String>) -> Response {
    match t.project_grants(&id).await {
        Ok(grants) => Json(ProjectGrants { grants }).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn revoke(
    State(t): State<Arc<Threads>>,
    Path((id, tool)): Path<(String, String)>,
) -> Response {
    match t.revoke_project_grant(&id, &tool).await {
        Ok(()) => axum::http::StatusCode::NO_CONTENT.into_response(),
        Err(e) => e.into_response(),
    }
}
