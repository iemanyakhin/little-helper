//! Voice input calls (spec: voice-input).

use std::time::Duration;

use lh_proto::voice::{SttModelRequest, SttModelStatus, SttResult};

use crate::{Daemon, Error};

/// Recognition of a long recording on a slow machine can take a while.
const STT_TIMEOUT: Duration = Duration::from_secs(600);

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

impl Daemon {
    /// `POST /v1/stt`: recognize a recording. `mime` is a hint (`audio/wav`, `audio/webm`, …).
    pub async fn stt(
        &self,
        audio: Vec<u8>,
        mime: &str,
        language: Option<&str>,
        workspace: Option<&str>,
    ) -> Result<SttResult, Error> {
        let mut q: Vec<String> = Vec::new();
        if let Some(l) = language {
            q.push(format!("language={}", enc(l)));
        }
        if let Some(w) = workspace {
            q.push(format!("workspace={}", enc(w)));
        }
        let path = if q.is_empty() {
            "/v1/stt".to_string()
        } else {
            format!("/v1/stt?{}", q.join("&"))
        };
        let r = self
            .req(&self.stream_http, reqwest::Method::POST, &path)
            .timeout(STT_TIMEOUT)
            .header(reqwest::header::CONTENT_TYPE, mime)
            .body(audio)
            .send()
            .await?;
        Ok(Self::check(r).await?.json().await?)
    }

    /// `GET /v1/stt/model`.
    pub async fn stt_model(&self) -> Result<SttModelStatus, Error> {
        self.get("/v1/stt/model").await
    }

    /// `POST /v1/stt/model`: start the download (default: the model of the settings).
    pub async fn stt_model_download(&self, model: Option<&str>) -> Result<SttModelStatus, Error> {
        self.post(
            "/v1/stt/model",
            &SttModelRequest {
                model: model.map(str::to_string),
            },
        )
        .await
    }
}

/// MIME type for a file name (what `POST /v1/stt` gets as a hint).
pub fn audio_mime(name: &str) -> &'static str {
    let ext = name
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "wav" | "wave" => "audio/wav",
        "webm" => "audio/webm",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "m4a" | "mp4" | "aac" => "audio/mp4",
        "caf" => "audio/x-caf",
        "aif" | "aiff" => "audio/aiff",
        "flac" => "audio/flac",
        _ => "application/octet-stream",
    }
}
