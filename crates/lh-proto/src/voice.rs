//! Voice input (change add-voice-input; spec: voice-input).
//!
//! - `POST /v1/stt?language=auto|ru|en&workspace=<id>` — body: the recording (WAV, WebM, Ogg,
//!   MP4/M4A; `Content-Type` is a hint) → [`SttResult`]. The audio is never stored.
//! - `GET /v1/stt/model` — [`SttModelStatus`]; `POST /v1/stt/model` ([`SttModelRequest`]) —
//!   download the model in the background; progress through `GET`.

use serde::{Deserialize, Serialize};

use crate::routing::RouteDecision;

/// Recognized text.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SttResult {
    /// The text, empty when nothing was said.
    pub text: String,
    /// `ru` or `en`.
    pub language: String,
    /// Length of the recording.
    pub duration_ms: u64,
    /// Time spent recognizing.
    pub elapsed_ms: u64,
    /// The recognizer used (`local/whisper`) and the model file id (`small`).
    pub engine: String,
    pub model: String,
    /// The routing decision (class `stt`).
    pub route: RouteDecision,
}

/// One offered speech model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SttModelInfo {
    pub id: String,
    pub bytes: u64,
    /// The file is downloaded and complete.
    pub ready: bool,
}

/// `GET /v1/stt/model`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SttModelStatus {
    /// The model of the settings (`voice_input.model`).
    pub model: String,
    /// `missing`, `downloading`, `ready` or `failed`.
    pub state: String,
    /// Bytes downloaded so far (during a download) and the full size.
    pub downloaded: u64,
    pub total: u64,
    /// Why the last download failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The model is in memory now.
    pub loaded: bool,
    /// Where models are kept (the cache directory).
    pub dir: String,
    pub models: Vec<SttModelInfo>,
}

/// `POST /v1/stt/model`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SttModelRequest {
    /// Model id; default: the model of the settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

pub const STT_MISSING: &str = "missing";
pub const STT_DOWNLOADING: &str = "downloading";
pub const STT_READY: &str = "ready";
pub const STT_FAILED: &str = "failed";

/// Error code: the speech model is not downloaded (HTTP 409).
pub const STT_MODEL_MISSING: &str = "stt_model_missing";
/// Error code: no recognizer may be used (privacy/availability, HTTP 409).
pub const STT_UNAVAILABLE: &str = "stt_unavailable";
/// Error code: the recording could not be read (HTTP 400/413/422).
pub const STT_BAD_AUDIO: &str = "bad_audio";
