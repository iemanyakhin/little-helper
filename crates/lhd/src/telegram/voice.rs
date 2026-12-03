//! Voice in Telegram (spec: telegram-voice; change add-telegram-voice, plan A3).
//!
//! - **In:** a voice message from the owner's chat is downloaded into memory (`getFile`, then
//!   the file URL), recognized by the daemon's recognizer ([`crate::voice::Voice`], local
//!   whisper.cpp by default, routing class `stt`) and then handled like a typed message: a
//!   capture answered «Во «Входящих»: … (голос)», or a question to the assistant in chat mode
//!   or when the words start with «вопрос» / «?». The audio is never written to disk and is
//!   dropped as soon as it is recognized; the text is never logged.
//! - **Out:** assistant answers and the morning brief carry a button «Ответить голосом». A
//!   press renders the text with the reading voices ([`crate::speech::Speaker::render_voice`]),
//!   encodes it as Ogg/Opus in memory and sends it with `sendVoice`. Without a voice or an
//!   encoder the button is not shown, and a failure is answered with text. Voice is only ever
//!   sent in answer to a press; inside the quiet hours it arrives without a sound, like the
//!   quiet-hours rules of nudges.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use lh_core::i18n::{Lang, t};
use lh_core::tr;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{ApiError, BotApi, CallbackQuery, Telegram, envelope};
use crate::voice::SttError;

/// Button data of «Ответить голосом»: `vo:<n>`.
pub(super) const CB_VOICE: &str = "vo:";
/// Texts kept for the voice button (oldest dropped first).
const KEEP_TEXTS: usize = 64;
/// The Bot API serves files up to 20 MB to bots.
pub const MAX_DOWNLOAD: usize = 20 * 1024 * 1024;
/// Timeout of a file download and of `sendVoice`.
const FILE_TIMEOUT: Duration = Duration::from_secs(120);

/// A voice note (`message.voice`).
#[derive(Debug, Clone, Deserialize)]
pub struct VoiceNote {
    pub file_id: String,
    /// Seconds.
    #[serde(default)]
    pub duration: u64,
    pub mime_type: Option<String>,
    pub file_size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct File {
    file_path: Option<String>,
    file_size: Option<u64>,
}

#[derive(Deserialize)]
struct SentVoice {
    message_id: i64,
}

/// Texts that a voice button can still read.
#[derive(Default)]
pub(super) struct Speakable {
    next: u64,
    texts: VecDeque<(u64, String)>,
}

/// What a recognized voice message asks for.
#[derive(Debug, PartialEq, Eq)]
pub enum VoiceIntent<'a> {
    /// A question to the assistant (the text without «вопрос» / «?»).
    Ask(&'a str),
    /// Anything else: capture (or chat, in chat mode).
    Say(&'a str),
}

/// «вопрос, …» or «? …» at the start of a dictated text asks the assistant once.
pub fn voice_intent(text: &str) -> VoiceIntent<'_> {
    if let Some(q) = super::chat::question(text) {
        return VoiceIntent::Ask(q);
    }
    let t = text.trim_start();
    for w in ["вопрос", "Вопрос", "ВОПРОС", "question", "Question"] {
        if let Some(rest) = t.strip_prefix(w)
            && !rest.starts_with(|c: char| c.is_alphanumeric())
        {
            let rest = rest.trim_start_matches(|c: char| {
                c.is_whitespace() || matches!(c, ',' | '.' | ':' | '—' | '-' | '!')
            });
            return VoiceIntent::Ask(rest.trim());
        }
    }
    VoiceIntent::Say(text.trim())
}

/// Insert the «(голос)» mark at the end of the first line of a capture reply.
pub fn mark_voice(reply: &str, lang: Lang) -> String {
    let mark = t(lang, "telegram.voice_mark");
    match reply.split_once('\n') {
        Some((first, rest)) => format!("{first}{mark}\n{rest}"),
        None => format!("{reply}{mark}"),
    }
}

/// The keyboard «Ответить голосом» for text `n`.
pub fn voice_keyboard(n: u64, lang: Lang) -> Value {
    json!({"inline_keyboard": [[{
        "text": t(lang, "telegram.voice_reply"),
        "callback_data": format!("{CB_VOICE}{n}"),
    }]]})
}

impl BotApi {
    /// `getFile`: the path of a file to download.
    async fn get_file(&self, token: &str, file_id: &str) -> Result<File, ApiError> {
        let body = json!({ "file_id": file_id });
        self.call(token, "getFile", &body, super::CALL_TIMEOUT)
            .await
    }

    /// Download a file into memory (at most [`MAX_DOWNLOAD`] bytes).
    async fn download(&self, token: &str, path: &str) -> Result<Vec<u8>, ApiError> {
        let url = format!("{}/file/bot{token}/{path}", self.base);
        let mut r = self
            .http
            .get(url)
            .timeout(FILE_TIMEOUT)
            .send()
            .await
            .map_err(ApiError::network)?;
        if !r.status().is_success() {
            return Err(ApiError {
                code: Some(r.status().as_u16() as i64),
                message: "file download failed".into(),
                retry_after: None,
            });
        }
        let mut out = Vec::new();
        while let Some(c) = r.chunk().await.map_err(ApiError::network)? {
            if out.len() + c.len() > MAX_DOWNLOAD {
                return Err(ApiError {
                    code: None,
                    message: "the file is larger than 20 MB".into(),
                    retry_after: None,
                });
            }
            out.extend_from_slice(&c);
        }
        Ok(out)
    }

    /// `sendVoice` with an Ogg/Opus file (multipart upload); the new message's id.
    pub async fn send_voice(
        &self,
        token: &str,
        chat_id: i64,
        ogg: Vec<u8>,
        duration_s: u64,
        reply_to: Option<i64>,
        silent: bool,
    ) -> Result<i64, ApiError> {
        let url = format!("{}/bot{token}/sendVoice", self.base);
        let part = reqwest::multipart::Part::bytes(ogg)
            .file_name("voice.ogg")
            .mime_str("audio/ogg")
            .map_err(ApiError::network)?;
        let mut form = reqwest::multipart::Form::new()
            .text("chat_id", chat_id.to_string())
            .text("duration", duration_s.to_string())
            .part("voice", part);
        if silent {
            form = form.text("disable_notification", "true");
        }
        if let Some(id) = reply_to {
            form = form.text(
                "reply_parameters",
                json!({"message_id": id, "allow_sending_without_reply": true}).to_string(),
            );
        }
        let r = self
            .http
            .post(url)
            .timeout(FILE_TIMEOUT)
            .multipart(form)
            .send()
            .await
            .map_err(ApiError::network)?;
        let status = r.status().as_u16() as i64;
        let text = r.text().await.map_err(ApiError::network)?;
        envelope::<SentVoice>(status, &text).map(|m| m.message_id)
    }

    /// `sendChatAction` (`typing`, `record_voice`).
    pub async fn chat_action(
        &self,
        token: &str,
        chat_id: i64,
        action: &str,
    ) -> Result<(), ApiError> {
        let body = json!({"chat_id": chat_id, "action": action});
        self.call::<Value>(token, "sendChatAction", &body, super::CALL_TIMEOUT)
            .await
            .map(|_| ())
    }

    /// `editMessageReplyMarkup`: put a keyboard under a sent message.
    pub async fn set_keyboard(
        &self,
        token: &str,
        chat_id: i64,
        message_id: i64,
        keyboard: &Value,
    ) -> Result<(), ApiError> {
        let body = json!({"chat_id": chat_id, "message_id": message_id, "reply_markup": keyboard});
        match self
            .call::<Value>(token, "editMessageReplyMarkup", &body, super::CALL_TIMEOUT)
            .await
        {
            Err(e) if e.not_modified() => Ok(()),
            r => r.map(|_| ()),
        }
    }
}

impl Telegram {
    /// Whether a voice reply can be made: a voice to read with and an Ogg/Opus encoder.
    pub(super) fn voice_replies(&self) -> bool {
        cfg!(feature = "opus") && self.speaker().is_some_and(|s| s.engine_check().is_ok())
    }

    /// Keep `text` for a voice button; the keyboard, or `None` when voice replies are off.
    pub(super) fn voice_button(&self, text: &str) -> Option<Value> {
        if text.trim().is_empty() || !self.voice_replies() {
            return None;
        }
        let mut s = self.speakable.lock().expect("speakable");
        s.next += 1;
        let n = s.next;
        s.texts.push_back((n, text.to_string()));
        while s.texts.len() > KEEP_TEXTS {
            s.texts.pop_front();
        }
        Some(voice_keyboard(n, self.lang()))
    }

    fn speakable_text(&self, n: u64) -> Option<String> {
        let s = self.speakable.lock().expect("speakable");
        s.texts
            .iter()
            .find(|(k, _)| *k == n)
            .map(|(_, t)| t.clone())
    }

    /// Put «Ответить голосом» under message `message_id` for `text` (best effort).
    pub(super) async fn offer_voice(&self, token: &str, chat: i64, message_id: i64, text: &str) {
        if let Some(kb) = self.voice_button(text)
            && let Err(e) = self.api.set_keyboard(token, chat, message_id, &kb).await
        {
            tracing::warn!("telegram: voice button not added: {e}");
        }
    }

    /// Whether now is inside the quiet hours (settings `nudges.quiet_hours`, local time).
    fn quiet_now(&self) -> bool {
        let Some(threads) = self.threads() else {
            return false;
        };
        let (from, to) = crate::scheduler::quiet(&self.settings.current().nudges);
        crate::scheduler::in_quiet(threads.time().now().time(), from, to)
    }

    /// A voice message from the owner: recognize it in the background (the poller goes on).
    pub(super) fn start_voice(
        self: &Arc<Self>,
        token: &str,
        chat: i64,
        message_id: i64,
        note: VoiceNote,
    ) {
        let me = self.clone();
        let token = token.to_string();
        tracing::info!(
            chat,
            message = message_id,
            seconds = note.duration,
            "telegram: voice message"
        );
        tokio::spawn(async move { me.voice_in(&token, chat, message_id, note).await });
    }

    async fn voice_in(self: Arc<Self>, token: &str, chat: i64, message_id: i64, note: VoiceNote) {
        let lang = self.lang();
        let reply = |key: String| {
            let me = self.clone();
            let token = token.to_string();
            async move { me.reply(&token, chat, &key, Some(message_id)).await }
        };
        let Some(voice) = self.voice() else {
            return reply(t(lang, "telegram.voice_unavailable").into()).await;
        };
        let max_s = u64::from(self.settings.current().voice_input.max_seconds);
        if note.duration > max_s || note.file_size.is_some_and(|b| b as usize > MAX_DOWNLOAD) {
            let msg = tr!(lang, "telegram.voice_too_long", seconds = max_s);
            return reply(msg).await;
        }
        let _ = self.api.chat_action(token, chat, "typing").await;
        let audio = match self.api.get_file(token, &note.file_id).await {
            Ok(File {
                file_path: Some(p),
                file_size,
            }) if file_size.is_none_or(|b| b as usize <= MAX_DOWNLOAD) => {
                self.api.download(token, &p).await
            }
            Ok(_) => Err(ApiError {
                code: None,
                message: "Telegram gave no file to download".into(),
                retry_after: None,
            }),
            Err(e) => Err(e),
        };
        let audio = match audio {
            Ok(a) => a,
            Err(e) => {
                tracing::warn!(message = message_id, "telegram: voice download failed: {e}");
                return reply(t(lang, "telegram.voice_download_failed").into()).await;
            }
        };
        let mime = note.mime_type.clone().or(Some("audio/ogg".into()));
        // `audio` moves into the recognizer and is dropped there: nothing reaches the disk
        let text = match voice.transcribe(audio, mime, None, None).await {
            Ok(r) => r.text,
            Err(e) => {
                tracing::warn!(
                    message = message_id,
                    code = e.code(),
                    "telegram: voice not recognized: {e}"
                );
                let msg = match &e {
                    SttError::Unavailable { missing: true, .. } => {
                        t(lang, "telegram.voice_model_missing").to_string()
                    }
                    SttError::Unavailable { message, .. } => {
                        tr!(lang, "telegram.voice_no_engine", reason = message)
                    }
                    SttError::TooLong(s) => tr!(lang, "telegram.voice_too_long", seconds = s),
                    SttError::BadAudio(_) => t(lang, "telegram.voice_bad_audio").to_string(),
                    _ => t(lang, "telegram.voice_failed").to_string(),
                };
                return reply(msg).await;
            }
        };
        if text.trim().is_empty() {
            return reply(t(lang, "telegram.voice_empty").into()).await;
        }
        match voice_intent(&text) {
            VoiceIntent::Ask("") => reply(t(lang, "telegram.ask_empty").into()).await,
            VoiceIntent::Ask(q) => self.start_chat(token, chat, message_id, q.to_string()),
            VoiceIntent::Say(s) if self.chat_mode().await => {
                self.start_chat(token, chat, message_id, s.to_string())
            }
            VoiceIntent::Say(s) => {
                self.capture_from(token, chat, message_id, s.to_string(), true)
                    .await
            }
        }
    }

    /// «Ответить голосом» was pressed (by the owner).
    pub(super) async fn voice_pressed(self: &Arc<Self>, token: &str, q: &CallbackQuery, n: &str) {
        let lang = self.lang();
        let text = n.parse::<u64>().ok().and_then(|n| self.speakable_text(n));
        let (Some(text), Some(m)) = (text, q.message.clone()) else {
            let _ = self
                .api
                .answer_callback(token, &q.id, t(lang, "telegram.voice_gone"))
                .await;
            return;
        };
        let _ = self
            .api
            .answer_callback(token, &q.id, t(lang, "telegram.voice_preparing"))
            .await;
        let me = self.clone();
        let token = token.to_string();
        tokio::spawn(async move {
            me.voice_out(&token, m.chat.id, m.message_id, &text).await;
        });
    }

    async fn voice_out(&self, token: &str, chat: i64, reply_to: i64, text: &str) {
        let lang = self.lang();
        let _ = self.api.chat_action(token, chat, "record_voice").await;
        let fail = |reason: String| async move {
            tracing::warn!("telegram: voice reply failed: {reason}");
            let msg: String = tr!(lang, "telegram.voice_reply_failed", reason = reason);
            self.reply(token, chat, &msg, Some(reply_to)).await;
        };
        let Some(speaker) = self.speaker() else {
            return fail("no speaker".into()).await;
        };
        let pcm = match speaker.render_voice(text).await {
            Ok(p) => p,
            Err(e) => return fail(e.to_string()).await,
        };
        let seconds = pcm.duration_ms().div_ceil(1000);
        let ogg = match encode(pcm).await {
            Ok(b) => b,
            Err(e) => return fail(e).await,
        };
        let silent = self.quiet_now();
        match self
            .api
            .send_voice(token, chat, ogg, seconds, Some(reply_to), silent)
            .await
        {
            Ok(_) => tracing::info!(seconds, silent, "telegram: voice reply sent"),
            Err(e) => fail(e.to_string()).await,
        }
    }
}

/// Ogg/Opus from 16 kHz samples, off the async threads.
async fn encode(pcm: lh_voice::Pcm) -> Result<Vec<u8>, String> {
    #[cfg(feature = "opus")]
    {
        tokio::task::spawn_blocking(move || lh_voice::ogg_opus::encode(&pcm))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    }
    #[cfg(not(feature = "opus"))]
    {
        drop(pcm);
        Err("this build has no Ogg/Opus encoder (feature `opus`)".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intents() {
        assert_eq!(
            voice_intent("Вопрос, когда у меня встреча?"),
            VoiceIntent::Ask("когда у меня встреча?")
        );
        assert_eq!(
            voice_intent("вопрос: что в планах"),
            VoiceIntent::Ask("что в планах")
        );
        assert_eq!(
            voice_intent("? сколько дел"),
            VoiceIntent::Ask("сколько дел")
        );
        assert_eq!(voice_intent("вопрос"), VoiceIntent::Ask(""));
        assert_eq!(
            voice_intent("вопросы к Олегу подготовить"),
            VoiceIntent::Say("вопросы к Олегу подготовить")
        );
        assert_eq!(
            voice_intent(" купить хлеб "),
            VoiceIntent::Say("купить хлеб")
        );
    }

    #[test]
    fn voice_mark_goes_on_the_first_line() {
        assert_eq!(
            mark_voice("Во «Входящих»: хлеб", Lang::Ru),
            "Во «Входящих»: хлеб (голос)"
        );
        assert_eq!(mark_voice("a\nb", Lang::En), "a (voice)\nb");
    }
}
