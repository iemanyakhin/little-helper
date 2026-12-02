//! Clarify HTTP API (spec: tasks-clarify):
//!
//! - `POST /v1/inbox/{id}/clarify|accept|reject`
//! - `POST /v1/inbox/clarify`, `POST /v1/inbox/accept` (batches), `GET /v1/inbox/suggestions`
//!
//! `GET /v1/tasks` and `GET /v1/projects` live in `tasks_api.rs` (spec: tasks-lists).

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use lh_proto::{
    AcceptRequest, ApiError, BatchAcceptRequest, BatchClarifyRequest, CardList, RejectRequest,
    Rejected,
};
use serde::de::DeserializeOwned;

use crate::clarify::{Clarify, ClarifyError};

pub fn routes() -> Router<Arc<Clarify>> {
    Router::new()
        .route("/v1/inbox/clarify", post(clarify_batch))
        .route("/v1/inbox/accept", post(accept_batch))
        .route("/v1/inbox/suggestions", get(cards))
        .route("/v1/inbox/{id}/clarify", post(clarify_one))
        .route("/v1/inbox/{id}/accept", post(accept_one))
        .route("/v1/inbox/{id}/reject", post(reject_one))
}

impl IntoResponse for ClarifyError {
    fn into_response(self) -> Response {
        let status = match &self {
            ClarifyError::Invalid(_) => StatusCode::BAD_REQUEST,
            ClarifyError::NotFound(_) => StatusCode::NOT_FOUND,
            ClarifyError::Conflict(_) | ClarifyError::ModuleDisabled | ClarifyError::NoModel => {
                StatusCode::CONFLICT
            }
            ClarifyError::Model(_) => StatusCode::BAD_GATEWAY,
            ClarifyError::Internal(m) => {
                tracing::error!("clarify: {m}");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, Json(ApiError::new(self.code(), self.to_string()))).into_response()
    }
}

/// An empty body counts as `{}`.
fn body<T: DeserializeOwned + Default>(b: &Bytes) -> Result<T, ClarifyError> {
    if b.iter().all(u8::is_ascii_whitespace) {
        return Ok(T::default());
    }
    serde_json::from_slice(b).map_err(|e| ClarifyError::Invalid(format!("invalid body: {e}")))
}

fn reply<T: serde::Serialize>(r: Result<T, ClarifyError>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn clarify_one(State(c): State<Arc<Clarify>>, Path(id): Path<String>) -> Response {
    reply(c.clarify(&id).await)
}

async fn accept_one(State(c): State<Arc<Clarify>>, Path(id): Path<String>, b: Bytes) -> Response {
    let req: AcceptRequest = match body(&b) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    reply(c.accept(&id, req).await)
}

/// Body (optional): `{"part": N}` rejects only part N of a split card.
async fn reject_one(State(c): State<Arc<Clarify>>, Path(id): Path<String>, b: Bytes) -> Response {
    let req: RejectRequest = match body(&b) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    reply(
        c.reject(&id, req.part)
            .await
            .map(|()| Rejected { id, part: req.part }),
    )
}

async fn clarify_batch(State(c): State<Arc<Clarify>>, b: Bytes) -> Response {
    let req: BatchClarifyRequest = match body(&b) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    reply(c.clarify_batch(req).await)
}

async fn accept_batch(State(c): State<Arc<Clarify>>, b: Bytes) -> Response {
    let req: BatchAcceptRequest = match body(&b) {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    reply(c.accept_batch(req).await)
}

async fn cards(State(c): State<Arc<Clarify>>) -> Response {
    reply(c.cards().await.map(|cards| CardList { cards }))
}
