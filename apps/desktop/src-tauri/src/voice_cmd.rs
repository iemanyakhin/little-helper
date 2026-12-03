//! Tauri commands of voice input (change add-voice-input): the webview records with
//! MediaRecorder, converts to 16 kHz WAV when it can and hands the bytes over as base64; the
//! daemon recognizes them (`POST /v1/stt`) and keeps nothing.

use base64::Engine;
use lh_proto::voice::{SttModelStatus, SttResult};
use tauri::State;

use crate::core::{CmdError, Core, Result};

/// Largest recording accepted from the webview (base64 is decoded here first).
const MAX_AUDIO: usize = 64 * 1024 * 1024;

#[tauri::command]
pub async fn stt_transcribe(
    core: State<'_, Core>,
    audio: String,
    mime: String,
    language: Option<String>,
    workspace_id: Option<String>,
) -> Result<SttResult> {
    let bytes = decode_audio(&audio)?;
    core.stt_transcribe(bytes, &mime, language.as_deref(), workspace_id.as_deref())
        .await
}

#[tauri::command]
pub async fn stt_model_status(core: State<'_, Core>) -> Result<SttModelStatus> {
    core.stt_model_status().await
}

#[tauri::command]
pub async fn stt_model_download(
    core: State<'_, Core>,
    model: Option<String>,
) -> Result<SttModelStatus> {
    core.stt_model_download(model.as_deref()).await
}

/// Base64 from the webview → bytes, with a size limit.
pub fn decode_audio(audio: &str) -> Result<Vec<u8>> {
    if audio.len() > MAX_AUDIO / 3 * 4 + 4 {
        return Err(CmdError::new("bad_audio", "the recording is too large"));
    }
    base64::engine::general_purpose::STANDARD
        .decode(audio.trim())
        .map_err(|e| CmdError::new("bad_audio", format!("not base64: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_from_the_webview_is_base64() {
        assert_eq!(decode_audio("UklGRg==").unwrap(), b"RIFF");
        assert_eq!(decode_audio("%%%").unwrap_err().code, "bad_audio");
    }
}
