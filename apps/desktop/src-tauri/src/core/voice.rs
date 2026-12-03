//! Voice input (change add-voice-input; daemon API `/v1/stt`, `/v1/stt/model`).

use lh_proto::voice::{SttModelStatus, SttResult};

use super::{CmdError, Core, Result};

impl Core {
    /// Recognize a recording (`POST /v1/stt`); the text goes back to the field it came from.
    pub async fn stt_transcribe(
        &self,
        audio: Vec<u8>,
        mime: &str,
        language: Option<&str>,
        workspace: Option<&str>,
    ) -> Result<SttResult> {
        if audio.is_empty() {
            return Err(CmdError::new("bad_audio", "the recording is empty"));
        }
        let mime = if mime.trim().is_empty() {
            "application/octet-stream"
        } else {
            mime
        };
        Ok(self.daemon().stt(audio, mime, language, workspace).await?)
    }

    /// `GET /v1/stt/model`.
    pub async fn stt_model_status(&self) -> Result<SttModelStatus> {
        Ok(self.daemon().stt_model().await?)
    }

    /// `POST /v1/stt/model`: start the download; progress through [`Core::stt_model_status`].
    pub async fn stt_model_download(&self, model: Option<&str>) -> Result<SttModelStatus> {
        Ok(self.daemon().stt_model_download(model).await?)
    }
}
