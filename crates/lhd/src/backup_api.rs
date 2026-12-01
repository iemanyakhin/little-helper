//! Backup HTTP API (spec: git-backup):
//!
//! - `GET /v1/backup`: status
//! - `POST /v1/backup/now`: export and commit now
//! - `POST /v1/backup/remote` `{url}`: set the remote (`null` clears it)
//! - `POST /v1/backup/restore` `{source, replace}`: restore memory from a backup repository

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use lh_proto::{ApiError, RestoreBackup, SetBackupRemote};

use crate::backup::{Backup, BackupError};

pub fn routes() -> Router<Arc<Backup>> {
    Router::new()
        .route("/v1/backup", get(status))
        .route("/v1/backup/now", post(now))
        .route("/v1/backup/remote", post(remote))
        .route("/v1/backup/restore", post(restore))
}

fn error(status: StatusCode, code: &str, message: impl Into<String>) -> Response {
    (status, Json(ApiError::new(code, message))).into_response()
}

impl IntoResponse for BackupError {
    fn into_response(self) -> Response {
        match self {
            BackupError::Conflict(m) => error(StatusCode::CONFLICT, "conflict", m),
            BackupError::Invalid(m) => error(StatusCode::BAD_REQUEST, "invalid_request", m),
            BackupError::Failed(m) => {
                tracing::warn!("backup error: {m}");
                // git output with credentials removed: useful to the user, so it is shown
                error(StatusCode::INTERNAL_SERVER_ERROR, "backup_failed", m)
            }
        }
    }
}

fn respond<T: serde::Serialize>(r: Result<T, BackupError>) -> Response {
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => e.into_response(),
    }
}

fn body<T: serde::de::DeserializeOwned + Default>(b: &Bytes) -> Result<T, BackupError> {
    if b.iter().all(u8::is_ascii_whitespace) {
        return Ok(T::default());
    }
    serde_json::from_slice(b).map_err(|e| BackupError::Invalid(format!("invalid JSON body: {e}")))
}

async fn status(State(b): State<Arc<Backup>>) -> Response {
    respond(b.status().await)
}

async fn now(State(b): State<Arc<Backup>>) -> Response {
    respond(b.now().await)
}

async fn remote(State(b): State<Arc<Backup>>, raw: Bytes) -> Response {
    respond(
        async {
            let r: SetBackupRemote = body(&raw)?;
            b.set_remote(r.url.as_deref()).await
        }
        .await,
    )
}

async fn restore(State(b): State<Arc<Backup>>, raw: Bytes) -> Response {
    respond(
        async {
            let r: RestoreBackup = body(&raw)?;
            b.restore(&r.source, r.replace).await
        }
        .await,
    )
}
