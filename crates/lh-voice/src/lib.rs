//! Speech recognition for Little Helper (change add-voice-input, ADR 0009).
//!
//! - [`audio`]: any supported upload → 16 kHz mono samples.
//! - [`models`]: the whisper.cpp models we offer, their files and SHA-256.
//! - [`ogg_opus`] (feature `opus`): 16 kHz mono → Ogg/Opus (Telegram voice replies).
//! - [`Transcriber`]: the engine contract; [`whisper::Whisper`] (feature `whisper`) is the real
//!   one, tests in the daemon use a fake.
//!
//! No `unsafe` here (ADR 0008): whisper-rs keeps its FFI to itself.

pub mod audio;
pub mod models;
#[cfg(feature = "opus")]
pub mod ogg_opus;
pub mod vad;
#[cfg(feature = "whisper")]
pub mod whisper;

use std::path::Path;

use serde::{Deserialize, Serialize};

pub use audio::{Pcm, SAMPLE_RATE};

/// Below this RMS level the recording is treated as silence (Whisper invents text on silence:
/// «Продолжение следует…»).
pub const SILENCE_RMS: f32 = 0.003;

#[derive(Debug, thiserror::Error)]
pub enum VoiceError {
    #[error("the recording is empty")]
    Empty,
    #[error("the recording is longer than {} s", max_ms / 1000)]
    TooLong { max_ms: u64 },
    #[error("unsupported or damaged audio: {0}")]
    Format(String),
    #[error("speech model: {0}")]
    Model(String),
    #[error("speech recognition failed: {0}")]
    Engine(String),
}

/// Which language to recognize.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// Detect: Russian or English, whichever is more likely.
    #[default]
    Auto,
    Ru,
    En,
}

impl Language {
    pub fn parse(s: &str) -> Option<Language> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Some(Language::Auto),
            "ru" => Some(Language::Ru),
            "en" => Some(Language::En),
            _ => None,
        }
    }

    pub fn code(self) -> Option<&'static str> {
        match self {
            Language::Auto => None,
            Language::Ru => Some("ru"),
            Language::En => Some("en"),
        }
    }
}

/// What to transcribe.
pub struct Request<'a> {
    pub pcm: &'a Pcm,
    pub language: Language,
    /// Initial prompt: a vocabulary of names and terms (ADR 0009: fixes «OpenSpec», «ГОСТ»).
    pub prompt: Option<String>,
}

/// The result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transcript {
    pub text: String,
    /// `ru` or `en`.
    pub language: String,
}

/// A speech recognition engine. Calls block (run them on a blocking thread).
pub trait Transcriber: Send + Sync {
    /// Transcribe with the model file at `model`, loading it when needed.
    fn transcribe(&self, model: &Path, req: &Request) -> Result<Transcript, VoiceError>;
    /// Whether a model is in memory.
    fn loaded(&self) -> bool;
    /// Drop the model from memory.
    fn unload(&self);
}

/// Trim Whisper's output: collapse whitespace, drop the bracketed non-speech marks it emits
/// for noise (`[музыка]`, `(смеется)`, `[BLANK_AUDIO]`).
pub fn clean_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut depth = 0u32;
    for c in raw.chars() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' if depth > 0 => depth -= 1,
            _ if depth > 0 => {}
            _ => out.push(c),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_parse() {
        assert_eq!(Language::parse("RU"), Some(Language::Ru));
        assert_eq!(Language::parse(""), Some(Language::Auto));
        assert_eq!(Language::parse("de"), None);
        assert_eq!(Language::En.code(), Some("en"));
    }

    #[test]
    fn non_speech_marks_are_dropped() {
        assert_eq!(clean_text(" [BLANK_AUDIO] "), "");
        assert_eq!(
            clean_text(" Позвонить Ивану  (смеется) завтра. "),
            "Позвонить Ивану завтра."
        );
    }
}
