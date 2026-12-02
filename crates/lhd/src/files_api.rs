//! File index and search HTTP API (specs: file-index, desktop-search; add-file-index design
//! §6): `GET /v1/index`, `POST|DELETE /v1/index/roots`, `POST /v1/index/rebuild`,
//! `GET /v1/index/file?path=`, `GET /v1/index/events` (SSE `index`), `GET /v1/search`.

use std::convert::Infallible;
use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use futures::Stream;
use lh_proto::ApiError;
use lh_proto::files::{INDEX_EVENT, IndexRootRequest, IndexedFile};
use serde::Deserialize;
use tokio::sync::broadcast::error::RecvError;

use crate::files::Files;

pub fn routes() -> Router<Arc<Files>> {
    Router::new()
        .route("/v1/index", get(status))
        .route("/v1/index/roots", post(add_root).delete(remove_root))
        .route("/v1/index/rebuild", post(rebuild))
        .route("/v1/index/file", get(file))
        .route("/v1/index/events", get(events))
        .route("/v1/search", get(search))
}

fn bad(code: &str, status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(ApiError::new(code, msg.into()))).into_response()
}

async fn status(State(f): State<Arc<Files>>) -> Response {
    Json(f.status().await).into_response()
}

/// The request body, or the error message.
fn body(bytes: &axum::body::Bytes) -> Result<IndexRootRequest, String> {
    serde_json::from_slice(bytes).map_err(|e| format!("expected {{\"path\": \"…\"}}: {e}"))
}

async fn add_root(State(f): State<Arc<Files>>, bytes: axum::body::Bytes) -> Response {
    let req = match body(&bytes) {
        Ok(r) => r,
        Err(e) => return bad("invalid_request", StatusCode::BAD_REQUEST, e),
    };
    match f.add_root(&req.path).await {
        Ok(()) => Json(f.status().await).into_response(),
        Err(e) => bad("invalid_request", StatusCode::BAD_REQUEST, e),
    }
}

#[derive(Deserialize)]
struct PathQuery {
    path: Option<String>,
}

async fn remove_root(
    State(f): State<Arc<Files>>,
    Query(q): Query<PathQuery>,
    bytes: axum::body::Bytes,
) -> Response {
    let path = match q.path {
        Some(p) => p,
        None => match body(&bytes) {
            Ok(r) => r.path,
            Err(e) => return bad("invalid_request", StatusCode::BAD_REQUEST, e),
        },
    };
    match f.remove_root(&path).await {
        Ok(true) => Json(f.status().await).into_response(),
        Ok(false) => bad(
            "not_found",
            StatusCode::NOT_FOUND,
            format!(
                "{path} is not in index.roots (project folders are indexed while the project is registered)"
            ),
        ),
        Err(e) => bad("invalid_request", StatusCode::BAD_REQUEST, e),
    }
}

async fn rebuild(State(f): State<Arc<Files>>) -> Response {
    f.request_rebuild();
    (StatusCode::ACCEPTED, Json(f.status().await)).into_response()
}

async fn file(State(f): State<Arc<Files>>, Query(q): Query<PathQuery>) -> Response {
    let Some(path) = q.path.filter(|p| !p.trim().is_empty()) else {
        return bad(
            "invalid_request",
            StatusCode::BAD_REQUEST,
            "path is required",
        );
    };
    if f.is_indexed(std::path::Path::new(&path)) {
        Json(IndexedFile { path }).into_response()
    } else {
        bad(
            "not_found",
            StatusCode::NOT_FOUND,
            format!("{path} is not an indexed file"),
        )
    }
}

#[derive(Deserialize)]
struct SearchQuery {
    #[serde(default)]
    q: String,
    project: Option<String>,
    /// One kind or several, comma-separated.
    kind: Option<String>,
    path: Option<String>,
    limit: Option<usize>,
}

async fn search(State(f): State<Arc<Files>>, Query(q): Query<SearchQuery>) -> Response {
    if q.q.trim().is_empty() {
        return bad("invalid_request", StatusCode::BAD_REQUEST, "q is required");
    }
    let project = match q
        .project
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        None => None,
        Some(key) => match f.project_id(key).await {
            Some(id) => Some(id),
            None => {
                return bad(
                    "not_found",
                    StatusCode::NOT_FOUND,
                    format!("project `{key}` not found"),
                );
            }
        },
    };
    let kinds: Vec<String> = q
        .kind
        .unwrap_or_default()
        .split(',')
        .map(|k| k.trim().to_string())
        .filter(|k| !k.is_empty())
        .collect();
    if let Some(k) = kinds
        .iter()
        .find(|k| !lh_office::KINDS.contains(&k.as_str()))
    {
        return bad(
            "invalid_request",
            StatusCode::BAD_REQUEST,
            format!(
                "unknown kind `{k}`; expected one of {}",
                lh_office::KINDS.join(", ")
            ),
        );
    }
    let under = q.path.map(std::path::PathBuf::from);
    match f
        .search(&q.q, project, kinds, under, q.limit.unwrap_or(30))
        .await
    {
        Ok(r) => Json(r).into_response(),
        Err(e) => bad("index_unavailable", StatusCode::SERVICE_UNAVAILABLE, e),
    }
}

async fn events(State(f): State<Arc<Files>>) -> impl IntoResponse {
    Sse::new(follow(f)).keep_alive(KeepAlive::new().interval(crate::api::KEEP_ALIVE))
}

fn follow(f: Arc<Files>) -> impl Stream<Item = Result<SseEvent, Infallible>> {
    let rx = f.subscribe();
    futures::stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(ev) => {
                    let data = serde_json::to_string(&ev).expect("json");
                    return Some((Ok(SseEvent::default().event(INDEX_EVENT).data(data)), rx));
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return None,
            }
        }
    })
}
