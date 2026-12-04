//! Workspace projects and templates HTTP API (specs: projects, project-templates,
//! workspace-links; add-projects design §7):
//!
//! - `GET|POST /v1/workspaces`, `POST /v1/workspaces/adopt`,
//!   `GET|PATCH|DELETE /v1/workspaces/{id}`, `POST /v1/workspaces/{id}/open`,
//!   `POST /v1/workspaces/{id}/post-create`, `POST /v1/workspaces/{id}/memory/export`,
//!   `PUT|DELETE /v1/workspaces/{id}/outcomes/{project_id}`,
//!   `GET /v1/workspaces/events` (SSE `workspace`)
//! - `GET|POST /v1/templates`, `GET /v1/templates/{name}`

use std::convert::Infallible;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use futures::Stream;
use lh_proto::ApiError;
use lh_proto::workspaces::{
    AdoptRequest, NewWorkspace, PostCreateRequest, SaveTemplate, WORKSPACE_EVENT, WorkspaceList,
    WorkspacePatch,
};
use serde::de::DeserializeOwned;
use tokio::sync::broadcast::error::RecvError;

use crate::workspaces::{WorkspaceError, Workspaces};

pub fn routes() -> Router<Arc<Workspaces>> {
    Router::new()
        .route("/v1/workspaces", get(list).post(create))
        .route("/v1/workspaces/adopt", post(adopt))
        .route("/v1/workspaces/events", get(events))
        .route(
            "/v1/workspaces/{id}",
            get(detail).patch(rename).delete(remove),
        )
        .route("/v1/workspaces/{id}/open", post(open))
        .route("/v1/workspaces/{id}/post-create", post(post_create))
        .route("/v1/workspaces/{id}/memory/export", post(export))
        .route(
            "/v1/workspaces/{id}/outcomes/{project_id}",
            put(link).delete(unlink),
        )
        .route("/v1/templates", get(templates).post(save_template))
        .route("/v1/templates/{name}", get(template))
}

impl IntoResponse for WorkspaceError {
    fn into_response(self) -> Response {
        let status = match &self {
            WorkspaceError::Invalid(_) => StatusCode::BAD_REQUEST,
            WorkspaceError::NotFound(_) => StatusCode::NOT_FOUND,
            WorkspaceError::Conflict(_) => StatusCode::CONFLICT,
            WorkspaceError::Internal(m) => {
                tracing::error!("workspaces: {m}");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, Json(ApiError::new(self.code(), self.to_string()))).into_response()
    }
}

fn reply<T: serde::Serialize>(r: Result<T, WorkspaceError>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => e.into_response(),
    }
}

fn created<T: serde::Serialize>(r: Result<T, WorkspaceError>) -> Response {
    match r {
        Ok(v) => (StatusCode::CREATED, Json(v)).into_response(),
        Err(e) => e.into_response(),
    }
}

fn body<T: DeserializeOwned>(b: &Bytes) -> Result<T, WorkspaceError> {
    serde_json::from_slice(b).map_err(|e| WorkspaceError::Invalid(format!("invalid body: {e}")))
}

async fn list(State(w): State<Arc<Workspaces>>) -> Response {
    reply(
        w.list()
            .await
            .map(|workspaces| WorkspaceList { workspaces }),
    )
}

async fn create(State(w): State<Arc<Workspaces>>, b: Bytes) -> Response {
    match body::<NewWorkspace>(&b) {
        Ok(req) => created(w.create(req).await),
        Err(e) => e.into_response(),
    }
}

async fn adopt(State(w): State<Arc<Workspaces>>, b: Bytes) -> Response {
    match body::<AdoptRequest>(&b) {
        Ok(req) if req.confirm => created(w.adopt(req).await),
        Ok(req) => reply(w.adopt(req).await),
        Err(e) => e.into_response(),
    }
}

async fn detail(State(w): State<Arc<Workspaces>>, Path(id): Path<String>) -> Response {
    reply(w.detail(&id).await)
}

async fn rename(State(w): State<Arc<Workspaces>>, Path(id): Path<String>, b: Bytes) -> Response {
    match body::<WorkspacePatch>(&b) {
        Ok(WorkspacePatch { name: Some(n) }) => reply(w.rename(&id, &n).await),
        Ok(_) => reply(w.workspace(&id).await),
        Err(e) => e.into_response(),
    }
}

async fn remove(
    State(w): State<Arc<Workspaces>>,
    Path(id): Path<String>,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> Response {
    let forget = match q.get("forget_memory").map(String::as_str) {
        None | Some("false") | Some("0") => false,
        Some("true") | Some("1") => true,
        Some(v) => {
            return WorkspaceError::Invalid(format!("`forget_memory` is true or false, not `{v}`"))
                .into_response();
        }
    };
    reply(
        w.remove(&id, forget)
            .await
            .map(|(id, n)| lh_proto::workspaces::WorkspaceRemoved {
                id,
                forgotten_facts: n,
            }),
    )
}

async fn open(State(w): State<Arc<Workspaces>>, Path(id): Path<String>) -> Response {
    reply(w.open(&id).await)
}

async fn post_create(
    State(w): State<Arc<Workspaces>>,
    Path(id): Path<String>,
    b: Bytes,
) -> Response {
    match body::<PostCreateRequest>(&b) {
        Ok(r) => reply(w.post_create(&id, r.approve).await),
        Err(e) => e.into_response(),
    }
}

async fn export(State(w): State<Arc<Workspaces>>, Path(id): Path<String>) -> Response {
    reply(w.export_memory(&id).await)
}

async fn link(
    State(w): State<Arc<Workspaces>>,
    Path((id, project_id)): Path<(String, String)>,
) -> Response {
    reply(w.link(&id, &project_id, true).await)
}

async fn unlink(
    State(w): State<Arc<Workspaces>>,
    Path((id, project_id)): Path<(String, String)>,
) -> Response {
    reply(w.link(&id, &project_id, false).await)
}

async fn templates(State(w): State<Arc<Workspaces>>) -> Response {
    reply(w.templates().await)
}

async fn template(State(w): State<Arc<Workspaces>>, Path(name): Path<String>) -> Response {
    reply(w.template(&name).await)
}

async fn save_template(State(w): State<Arc<Workspaces>>, b: Bytes) -> Response {
    match body::<SaveTemplate>(&b) {
        Ok(req) => created(w.save_template(req).await),
        Err(e) => e.into_response(),
    }
}

async fn events(State(w): State<Arc<Workspaces>>) -> impl IntoResponse {
    Sse::new(follow(w)).keep_alive(KeepAlive::new().interval(crate::api::KEEP_ALIVE))
}

fn follow(w: Arc<Workspaces>) -> impl Stream<Item = Result<SseEvent, Infallible>> {
    let rx = w.subscribe();
    futures::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    let data = serde_json::to_string(&ev).expect("json");
                    return Some((
                        Ok(SseEvent::default().event(WORKSPACE_EVENT).data(data)),
                        rx,
                    ));
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return None,
            }
        }
    })
}
