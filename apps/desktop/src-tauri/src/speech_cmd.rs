//! Tauri commands for reading aloud (change add-tts).

use lh_proto::speech::{SpeechStatus, VoiceList};
use tauri::State;

use crate::core::{Core, Result};

#[tauri::command]
pub async fn speech_status(core: State<'_, Core>) -> Result<SpeechStatus> {
    core.speech_status().await
}

#[tauri::command]
pub async fn speech_speak(
    core: State<'_, Core>,
    text: String,
    source: Option<String>,
    voice: Option<String>,
    rate: Option<u32>,
) -> Result<SpeechStatus> {
    core.speech_speak(text, source, voice, rate).await
}

#[tauri::command]
pub async fn speech_control(core: State<'_, Core>, action: String) -> Result<SpeechStatus> {
    core.speech_control(&action).await
}

#[tauri::command]
pub async fn speech_voices(core: State<'_, Core>) -> Result<VoiceList> {
    core.speech_voices().await
}

/// Download a neural voice (change simplify-voice-ux).
#[tauri::command]
pub async fn speech_voice_download(core: State<'_, Core>, voice: String) -> Result<VoiceList> {
    core.speech_voice_download(voice).await
}
