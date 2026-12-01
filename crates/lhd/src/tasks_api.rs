//! Task list HTTP API (spec: tasks-lists):
//!
//! - `GET|POST /v1/tasks`, `GET|PATCH|DELETE /v1/tasks/{id}`,
//!   `POST /v1/tasks/{id}/complete|defer|move`, `GET /v1/tasks/events` (SSE `tasks_changed`)
//! - `GET|POST /v1/projects`, `GET|PATCH|DELETE /v1/projects/{id}`,
//!   `POST /v1/projects/{id}/complete`
//! - `GET /v1/lists/next|projects|waiting|someday`, `GET /v1/now`

use std::convert::Infallible;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, RawQuery, State};
use axum::http::StatusCode;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures::Stream;
use lh_proto::{
    ApiError, DeferRequest, Deleted, MoveRequest, NewProject, NewTask, ProjectCompleteRequest,
    ProjectList, ProjectPatch, TASKS_CHANGED, TaskList, TaskPatch,
};
use serde::de::DeserializeOwned;
use tokio::sync::broadcast::error::RecvError;

use crate::tasks::{NowQuery, Tasks, TasksError};

pub fn routes() -> Router<Arc<Tasks>> {
    Router::new()
        .route("/v1/tasks", get(list).post(create))
        .route("/v1/tasks/events", get(events))
        .route("/v1/tasks/{id}", get(get_one).patch(patch).delete(delete))
        .route("/v1/tasks/{id}/complete", post(complete))
        .route("/v1/tasks/{id}/defer", post(defer))
        .route("/v1/tasks/{id}/move", post(move_to))
        .route("/v1/projects", get(projects).post(create_project))
        .route(
            "/v1/projects/{id}",
            get(project).patch(patch_project).delete(delete_project),
        )
        .route("/v1/projects/{id}/complete", post(complete_project))
        .route("/v1/lists/next", get(next_list))
        .route("/v1/lists/projects", get(project_rows))
        .route("/v1/lists/waiting", get(waiting))
        .route("/v1/lists/someday", get(someday))
        .route("/v1/now", get(now))
}

impl IntoResponse for TasksError {
    fn into_response(self) -> Response {
        let status = match &self {
            TasksError::Invalid(_) => StatusCode::BAD_REQUEST,
            TasksError::NotFound(_) => StatusCode::NOT_FOUND,
            TasksError::Conflict(_) | TasksError::ModuleDisabled => StatusCode::CONFLICT,
            TasksError::Internal(m) => {
                tracing::error!("tasks: {m}");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, Json(ApiError::new(self.code(), self.to_string()))).into_response()
    }
}

/// An empty body counts as `{}`.
fn body<T: DeserializeOwned + Default>(b: &Bytes) -> Result<T, TasksError> {
    if b.iter().all(u8::is_ascii_whitespace) {
        return Ok(T::default());
    }
    serde_json::from_slice(b).map_err(|e| TasksError::Invalid(format!("invalid body: {e}")))
}

fn reply<T: serde::Serialize>(r: Result<T, TasksError>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => e.into_response(),
    }
}

/// Query pairs (repeated keys kept).
fn pairs(q: &Option<String>) -> Vec<(String, String)> {
    url::form_urlencoded::parse(q.as_deref().unwrap_or("").as_bytes())
        .into_owned()
        .collect()
}

fn first(p: &[(String, String)], key: &str) -> Option<String> {
    p.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
}

fn flag(p: &[(String, String)], key: &str) -> Result<bool, TasksError> {
    match first(p, key).as_deref() {
        None | Some("false") | Some("0") => Ok(false),
        Some("") | Some("true") | Some("1") => Ok(true),
        Some(v) => Err(TasksError::Invalid(format!(
            "`{key}` must be true or false, not `{v}`"
        ))),
    }
}

async fn list(State(t): State<Arc<Tasks>>, RawQuery(q): RawQuery) -> Response {
    let p = pairs(&q);
    let status = first(&p, "status").unwrap_or_else(|| "next".into());
    reply(
        t.list(
            &status,
            first(&p, "context").as_deref(),
            first(&p, "project_id").as_deref(),
        )
        .await
        .map(|items| TaskList { items }),
    )
}

async fn create(State(t): State<Arc<Tasks>>, b: Bytes) -> Response {
    let req: NewTask = match body(&b) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    match t.create(req).await {
        Ok(it) => (StatusCode::CREATED, Json(it)).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn get_one(State(t): State<Arc<Tasks>>, Path(id): Path<String>) -> Response {
    reply(t.get(&id).await)
}

async fn patch(State(t): State<Arc<Tasks>>, Path(id): Path<String>, b: Bytes) -> Response {
    match body::<TaskPatch>(&b) {
        Ok(p) => reply(t.patch(&id, p).await),
        Err(e) => e.into_response(),
    }
}

async fn delete(State(t): State<Arc<Tasks>>, Path(id): Path<String>) -> Response {
    reply(t.delete(&id).await.map(|()| Deleted { id }))
}

async fn complete(State(t): State<Arc<Tasks>>, Path(id): Path<String>) -> Response {
    reply(t.complete(&id).await)
}

async fn defer(State(t): State<Arc<Tasks>>, Path(id): Path<String>, b: Bytes) -> Response {
    match body::<DeferRequest>(&b) {
        Ok(r) => reply(t.defer(&id, r).await),
        Err(e) => e.into_response(),
    }
}

async fn move_to(State(t): State<Arc<Tasks>>, Path(id): Path<String>, b: Bytes) -> Response {
    match body::<MoveRequest>(&b) {
        Ok(r) => reply(t.move_to(&id, r).await),
        Err(e) => e.into_response(),
    }
}

async fn projects(State(t): State<Arc<Tasks>>, RawQuery(q): RawQuery) -> Response {
    let status = first(&pairs(&q), "status").unwrap_or_else(|| "active".into());
    reply(
        t.projects(&status)
            .await
            .map(|projects| ProjectList { projects }),
    )
}

async fn create_project(State(t): State<Arc<Tasks>>, b: Bytes) -> Response {
    let req: NewProject = match body(&b) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    match t.create_project(req).await {
        Ok(p) => (StatusCode::CREATED, Json(p)).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn project(State(t): State<Arc<Tasks>>, Path(id): Path<String>) -> Response {
    reply(t.project(&id).await)
}

async fn patch_project(State(t): State<Arc<Tasks>>, Path(id): Path<String>, b: Bytes) -> Response {
    match body::<ProjectPatch>(&b) {
        Ok(p) => reply(t.patch_project(&id, p).await),
        Err(e) => e.into_response(),
    }
}

async fn delete_project(State(t): State<Arc<Tasks>>, Path(id): Path<String>) -> Response {
    reply(t.delete_project(&id).await.map(|()| Deleted { id }))
}

async fn complete_project(
    State(t): State<Arc<Tasks>>,
    Path(id): Path<String>,
    b: Bytes,
) -> Response {
    match body::<ProjectCompleteRequest>(&b) {
        Ok(r) => reply(t.complete_project(&id, r).await),
        Err(e) => e.into_response(),
    }
}

async fn next_list(State(t): State<Arc<Tasks>>, RawQuery(q): RawQuery) -> Response {
    let p = pairs(&q);
    let deferred = match flag(&p, "deferred") {
        Ok(d) => d,
        Err(e) => return e.into_response(),
    };
    reply(t.next_list(first(&p, "context").as_deref(), deferred).await)
}

async fn project_rows(State(t): State<Arc<Tasks>>, RawQuery(q): RawQuery) -> Response {
    let status = first(&pairs(&q), "status").unwrap_or_else(|| "active".into());
    reply(t.project_rows(&status).await)
}

async fn waiting(State(t): State<Arc<Tasks>>) -> Response {
    reply(t.waiting().await)
}

async fn someday(State(t): State<Arc<Tasks>>) -> Response {
    reply(t.someday().await)
}

async fn now(State(t): State<Arc<Tasks>>, RawQuery(q): RawQuery) -> Response {
    let p = pairs(&q);
    let limit = match first(&p, "limit") {
        Some(l) => match l.trim().parse::<usize>() {
            Ok(n) => Some(n),
            Err(_) => {
                return TasksError::Invalid(format!("`limit` must be a number, not `{l}`"))
                    .into_response();
            }
        },
        None => None,
    };
    let q = NowQuery {
        contexts: p
            .iter()
            .filter(|(k, _)| k == "context")
            .map(|(_, v)| v.clone())
            .collect(),
        time: first(&p, "time"),
        energy: first(&p, "energy"),
        limit,
    };
    reply(t.what_now(&q).await)
}

async fn events(State(t): State<Arc<Tasks>>) -> impl IntoResponse {
    Sse::new(follow(t)).keep_alive(KeepAlive::new().interval(crate::api::KEEP_ALIVE))
}

/// `tasks_changed` events from now on (no resume: clients re-read after reconnecting).
fn follow(t: Arc<Tasks>) -> impl Stream<Item = Result<SseEvent, Infallible>> {
    let rx = t.events().subscribe();
    futures::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    let data = serde_json::to_string(&ev).expect("json");
                    let e = SseEvent::default().event(TASKS_CHANGED).data(data);
                    return Some((Ok(e), rx));
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return None,
            }
        }
    })
}
