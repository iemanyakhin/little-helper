//! Speech HTTP API (change add-tts; feature `speech`):
//!
//! - `GET /v1/speech` → `SpeechStatus`
//! - `POST /v1/speech/speak {text, source?, voice?, rate?}` → `SpeechStatus` (202); 400
//!   `nothing_to_say`, 503 `no_voice`
//! - `POST /v1/speech/pause|resume|stop` → `SpeechStatus`
//! - `GET /v1/speech/voices` → `VoiceList` (installed voices, the downloadable neural voices)
//! - `POST /v1/speech/voices/download {voice}` → `VoiceList` (202); 400 for an unknown voice

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use lh_proto::ApiError;
use lh_proto::speech::{NO_VOICE, NOTHING_TO_SAY, SpeakRequest, VoiceDownloadRequest};

use crate::speech::{SpeakError, Speaker};

pub fn routes() -> Router<Arc<Speaker>> {
    Router::new()
        .route("/v1/speech", get(status))
        .route("/v1/speech/speak", post(speak))
        .route("/v1/speech/pause", post(pause))
        .route("/v1/speech/resume", post(resume))
        .route("/v1/speech/stop", post(stop))
        .route("/v1/speech/voices", get(voices))
        .route("/v1/speech/voices/download", post(download))
}

impl IntoResponse for SpeakError {
    fn into_response(self) -> Response {
        let (status, code) = match &self {
            SpeakError::NoVoice(_) => (StatusCode::SERVICE_UNAVAILABLE, NO_VOICE),
            SpeakError::NothingToSay => (StatusCode::BAD_REQUEST, NOTHING_TO_SAY),
            SpeakError::Render(_) => (StatusCode::INTERNAL_SERVER_ERROR, "internal"),
        };
        (status, Json(ApiError::new(code, self.to_string()))).into_response()
    }
}

async fn status(State(s): State<Arc<Speaker>>) -> Response {
    Json(s.status()).into_response()
}

async fn speak(State(s): State<Arc<Speaker>>, b: Bytes) -> Response {
    let req: SpeakRequest = match serde_json::from_slice(&b) {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(ApiError::new(
                    "invalid_request",
                    format!("invalid body: {e}"),
                )),
            )
                .into_response();
        }
    };
    match s.speak(req).await {
        Ok(st) => (StatusCode::ACCEPTED, Json(st)).into_response(),
        Err(e) => e.into_response(),
    }
}

async fn pause(State(s): State<Arc<Speaker>>) -> Response {
    Json(s.pause()).into_response()
}

async fn resume(State(s): State<Arc<Speaker>>) -> Response {
    Json(s.resume()).into_response()
}

async fn stop(State(s): State<Arc<Speaker>>) -> Response {
    Json(s.stop()).into_response()
}

async fn voices(State(s): State<Arc<Speaker>>) -> Response {
    Json(s.voices().await).into_response()
}

async fn download(State(s): State<Arc<Speaker>>, b: Bytes) -> Response {
    let req: VoiceDownloadRequest = match serde_json::from_slice(&b) {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(ApiError::new(
                    "invalid_request",
                    format!("invalid body: {e}"),
                )),
            )
                .into_response();
        }
    };
    match s.download_voice(&req.voice).await {
        Ok(v) => (StatusCode::ACCEPTED, Json(v)).into_response(),
        Err(m) => (
            StatusCode::BAD_REQUEST,
            Json(ApiError::new("invalid_request", m)),
        )
            .into_response(),
    }
}
