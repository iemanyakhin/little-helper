//! Model routing HTTP API (change add-model-routing; spec: model-routing):
//!
//! - `GET /v1/routing` — policy, task classes, key terms, spend, recent decisions
//! - `PUT /v1/routing` — save `policy.yaml` (validated)
//! - `POST /v1/route/explain` — the decision for a task without calling a model

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use lh_proto::ApiError;
use lh_proto::routing::{ExplainRequest, RoutingPolicy};

use crate::routing::{Origin, RouteCtx, Router as ModelRouter, classify};

pub fn routes() -> Router<Arc<ModelRouter>> {
    Router::new()
        .route("/v1/routing", get(view).put(save))
        .route("/v1/route/explain", post(explain))
}

fn bad(m: impl Into<String>) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(ApiError::new("invalid_request", m)),
    )
        .into_response()
}

async fn view(State(r): State<Arc<ModelRouter>>) -> Response {
    Json(r.view().await).into_response()
}

async fn save(State(r): State<Arc<ModelRouter>>, body: Bytes) -> Response {
    let p: RoutingPolicy = match serde_json::from_slice(&body) {
        Ok(p) => p,
        Err(e) => return bad(format!("invalid body: {e}")),
    };
    match r.save_policy(&p) {
        Ok(()) => Json(r.view().await).into_response(),
        Err(e) => bad(e),
    }
}

async fn explain(State(r): State<Arc<ModelRouter>>, body: Bytes) -> Response {
    let q: ExplainRequest = match serde_json::from_slice(&body) {
        Ok(q) => q,
        Err(e) => return bad(format!("invalid body: {e}")),
    };
    if q.task.trim().is_empty() {
        return bad("`task` must not be empty");
    }
    let origin = match q.origin.as_deref() {
        None => Origin::Interactive,
        Some(o) => match Origin::parse(o) {
            Some(o) => o,
            None => return bad("`origin`: use interactive, agent or background"),
        },
    };
    let mut task = classify(&q.task);
    let mut requested = q.model.clone().unwrap_or_else(|| "auto".into());
    // free text that needs deep work routes to the deep class
    if task == "deep" {
        task = "chat".into();
        if requested == "auto" {
            requested = "class:deep".into();
        }
    }
    let workspace = match &q.workspace {
        Some(w) => match r.workspace_id(w).await {
            Some(id) => Some(id),
            None => {
                return (
                    StatusCode::NOT_FOUND,
                    Json(ApiError::new(
                        "not_found",
                        format!("project `{w}` not found"),
                    )),
                )
                    .into_response();
            }
        },
        None => None,
    };
    let d = r
        .explain(
            &requested,
            &RouteCtx {
                origin,
                task,
                workspace,
            },
        )
        .await;
    Json(d).into_response()
}
