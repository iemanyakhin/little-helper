//! Voice input HTTP API (change add-voice-input; spec: voice-input):
//!
//! - `POST /v1/stt?language=&workspace=` — body: the recording → `SttResult`
//! - `GET /v1/stt/model` — model status and download progress
//! - `POST /v1/stt/model` — start the model download

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use lh_proto::ApiError;
use lh_proto::voice::SttModelRequest;
use serde::Deserialize;

use crate::voice::{MAX_UPLOAD, SttError, Voice};

pub fn routes() -> Router<Arc<Voice>> {
    Router::new()
        .route(
            "/v1/stt",
            post(transcribe).layer(DefaultBodyLimit::max(MAX_UPLOAD)),
        )
        .route("/v1/stt/model", get(status).post(download))
}

impl IntoResponse for SttError {
    fn into_response(self) -> Response {
        let status = match &self {
            SttError::Unavailable { .. } => StatusCode::CONFLICT,
            SttError::BadAudio(_) => StatusCode::UNPROCESSABLE_ENTITY,
            SttError::TooLong(_) => StatusCode::PAYLOAD_TOO_LARGE,
            SttError::Invalid(_) => StatusCode::BAD_REQUEST,
            SttError::Internal(m) => {
                tracing::error!("stt: {m}");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, Json(ApiError::new(self.code(), self.to_string()))).into_response()
    }
}

#[derive(Debug, Default, Deserialize)]
struct SttQuery {
    language: Option<String>,
    workspace: Option<String>,
}

async fn transcribe(
    State(v): State<Arc<Voice>>,
    Query(q): Query<SttQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let mime = headers
        .get(header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .map(str::to_string)
        .filter(|m| m != "application/octet-stream");
    match v
        .transcribe(
            body.to_vec(),
            mime,
            q.language.as_deref(),
            q.workspace.as_deref(),
        )
        .await
    {
        Ok(r) => Json(r).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn status(State(v): State<Arc<Voice>>) -> Response {
    Json(v.status()).into_response()
}

async fn download(State(v): State<Arc<Voice>>, body: Bytes) -> Response {
    let req: SttModelRequest = if body.is_empty() {
        SttModelRequest::default()
    } else {
        match serde_json::from_slice(&body) {
            Ok(r) => r,
            Err(e) => {
                return SttError::Invalid(format!("invalid body: {e}")).into_response();
            }
        }
    };
    match v.start_download(req.model.as_deref()) {
        Ok(s) => (StatusCode::ACCEPTED, Json(s)).into_response(),
        Err(e) => e.into_response(),
    }
}
