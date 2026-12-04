//! Reading aloud (change add-tts; daemon API `/v1/speech*`): the «Озвучить» button, `/say` and
//! the voice settings.

use lh_proto::speech::{SpeakRequest, SpeechStatus, VoiceDownloadRequest, VoiceList};

use super::{Core, Result};

impl Core {
    /// What the speaker is doing (`GET /v1/speech`), polled while a reading runs.
    pub async fn speech_status(&self) -> Result<SpeechStatus> {
        Ok(self.daemon().get("/v1/speech").await?)
    }

    /// Start reading `text` (`POST /v1/speech/speak`); `source` names the message.
    pub async fn speech_speak(
        &self,
        text: String,
        source: Option<String>,
        voice: Option<String>,
        rate: Option<u32>,
    ) -> Result<SpeechStatus> {
        Ok(self
            .daemon()
            .post(
                "/v1/speech/speak",
                &SpeakRequest {
                    text,
                    source,
                    voice,
                    rate,
                },
            )
            .await?)
    }

    /// `pause`, `resume` or `stop`.
    pub async fn speech_control(&self, action: &str) -> Result<SpeechStatus> {
        if !matches!(action, "pause" | "resume" | "stop") {
            return Err(super::CmdError::new(
                "invalid_request",
                format!("unknown speech action `{action}`"),
            ));
        }
        Ok(self
            .daemon()
            .post(&format!("/v1/speech/{action}"), &serde_json::json!({}))
            .await?)
    }

    /// Russian and English voices of this computer (`GET /v1/speech/voices`).
    pub async fn speech_voices(&self) -> Result<VoiceList> {
        Ok(self.daemon().get("/v1/speech/voices").await?)
    }

    /// Start downloading a neural voice (`POST /v1/speech/voices/download`).
    pub async fn speech_voice_download(&self, voice: String) -> Result<VoiceList> {
        Ok(self
            .daemon()
            .post(
                "/v1/speech/voices/download",
                &VoiceDownloadRequest { voice },
            )
            .await?)
    }
}
