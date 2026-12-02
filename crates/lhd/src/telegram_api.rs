//! Telegram HTTP API (spec: telegram-bot, "Pairing", "Telegram status and test API"):
//!
//! - `GET /v1/telegram` (status, `getMe`)
//! - `POST /v1/telegram/pair` (one-time code; turns `telegram.enabled` on)
//! - `DELETE /v1/telegram/owner` (unpair)
//! - `POST /v1/telegram/test` (a test message to the owner)

use std::sync::Arc;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use lh_proto::ApiError;

use crate::telegram::{Telegram, TelegramError};

/// Text of `POST /v1/telegram/test`.
pub const TEST_TEXT: &str = "Little Helper на связи. Это проверочное сообщение.";

pub fn routes() -> Router<Arc<Telegram>> {
    Router::new()
        .route("/v1/telegram", get(status))
        .route("/v1/telegram/pair", post(pair))
        .route("/v1/telegram/owner", delete(unpair))
        .route("/v1/telegram/test", post(test))
}

impl IntoResponse for TelegramError {
    fn into_response(self) -> Response {
        let (status, code) = match &self {
            TelegramError::Conflict(_) => (StatusCode::CONFLICT, "conflict"),
            TelegramError::Upstream(_) => (StatusCode::BAD_GATEWAY, "telegram_error"),
            TelegramError::Internal(m) => {
                tracing::error!("telegram: {m}");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal")
            }
        };
        (status, Json(ApiError::new(code, self.to_string()))).into_response()
    }
}

async fn status(State(t): State<Arc<Telegram>>) -> Response {
    Json(t.status().await).into_response()
}

async fn pair(State(t): State<Arc<Telegram>>) -> Response {
    match t.pair().await {
        Ok(p) => (StatusCode::CREATED, Json(p)).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn unpair(State(t): State<Arc<Telegram>>) -> Response {
    match t.unpair().await {
        Ok(was) => Json(serde_json::json!({"unpaired": was})).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn test(State(t): State<Arc<Telegram>>) -> Response {
    match t.send_to_owner(TEST_TEXT).await {
        Ok(s) => Json(s).into_response(),
        Err(e) => e.into_response(),
    }
}
