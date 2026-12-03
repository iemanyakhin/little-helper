//! Speech output on request (change add-tts; feature `speech`): `GET /v1/speech`,
//! `POST /v1/speech/speak|pause|resume|stop`, `GET /v1/speech/voices`.

use serde::{Deserialize, Serialize};

/// What the speaker is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SpeechState {
    #[default]
    Idle,
    /// Rendering the first paragraph.
    Preparing,
    Playing,
    Paused,
}

/// `GET /v1/speech` and the answer of every speech command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SpeechStatus {
    pub state: SpeechState,
    /// What is being read, as the client named it in [`SpeakRequest::source`] (a message
    /// key, `say`, `tool`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Paragraph being read (0-based) and how many there are.
    #[serde(default)]
    pub paragraph: usize,
    #[serde(default)]
    pub paragraphs: usize,
    /// 0.0-1.0 of the whole text.
    #[serde(default)]
    pub progress: f64,
    /// Why the last reading stopped early (engine failure).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// `POST /v1/speech/speak`: read `text` aloud, replacing what is being read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SpeakRequest {
    /// Markdown or plain text; code blocks, tables and URLs are skipped.
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Voice id for this reading only (default: the settings' voice for the text's language).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice: Option<String>,
    /// Words per minute for this reading only (default `speech.rate`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate: Option<u32>,
}

/// One installed voice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceInfo {
    pub id: String,
    pub name: String,
    /// `ru` or `en`.
    pub lang: String,
}

/// `GET /v1/speech/voices`: Russian and English voices of this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct VoiceList {
    /// `say`, `espeak-ng`, `piper`; absent when nothing can speak.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<String>,
    /// Why nothing can speak («нет голоса: …»).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unavailable: Option<String>,
    pub voices: Vec<VoiceInfo>,
}

/// Error code: no synthesizer or player on this machine.
pub const NO_VOICE: &str = "no_voice";
/// Error code: the text has nothing to read after skipping code, tables and URLs.
pub const NOTHING_TO_SAY: &str = "nothing_to_say";
