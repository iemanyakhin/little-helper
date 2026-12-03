//! Telegram bot (spec: telegram-bot; add-telegram-bot design).
//!
//! `lhd` long-polls the Bot API (`getUpdates`; no webhooks, the daemon listens on loopback
//! only). The offset and the paired owner chat live in `lh.db`. Only the owner's chat is
//! served: its texts go to the Inbox without a model call and are answered at once; `/inbox`,
//! `/brief` and `/help` are commands. Any other chat is ignored, except `/start <code>` with the
//! one-time code from `lh telegram pair`. Message texts are never logged, and the token never
//! appears in logs or errors (it is part of request URLs, which are stripped from errors).
//! [`TelegramChannel`] sends the morning brief (MarkdownV2, split under the length limit).

use lh_core::i18n::{Lang, t};
use lh_core::tr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use lh_platform::secrets::{MemoryStore, SecretStore};
use lh_proto::InboxItem;
use lh_proto::brief::Brief;
use lh_proto::telegram::{
    TelegramBot, TelegramOwner, TelegramPairing, TelegramSent, TelegramStatus,
};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::brief::{BriefChannel, BriefError, Briefs};
use crate::inbox::{Capture, Inbox};
use crate::settings::Settings;
use crate::speech::Speaker;
use crate::store::Store;
use crate::store::telegram::OwnerRow;
use crate::threads::Threads;

mod chat;
mod voice;
pub use chat::{answer_chunks, md_to_md2};
pub use voice::{VoiceIntent, VoiceNote, mark_voice, voice_intent};

/// Secret store account of the bot token.
pub const ACCOUNT: &str = "telegram";
/// Source channel of captured items.
pub const CHANNEL: &str = "telegram";
/// The public Bot API.
pub const API_BASE: &str = "https://api.telegram.org";
/// Most UTF-16 units in one message.
pub const MESSAGE_LIMIT: usize = 4096;
/// Pairing codes: length, lifetime, wrong tries before the code is void.
pub const CODE_LEN: usize = 8;
pub const CODE_TTL: Duration = Duration::from_secs(10 * 60);
pub const CODE_TRIES: u32 = 5;
/// Open items listed by `/inbox`.
pub const INBOX_LINES: usize = 20;
/// Characters of a captured text quoted in a reply.
pub const QUOTE_CHARS: usize = 80;
/// How long a missing token is remembered before the secret store is asked again.
const TOKEN_RECHECK: Duration = Duration::from_secs(60);
/// Timeout of `getMe` and `sendMessage`.
const CALL_TIMEOUT: Duration = Duration::from_secs(15);
/// Characters MarkdownV2 requires to be escaped.
pub(crate) const MD2_SPECIAL: &str = "_*[]()~`>#+-=|{}.!\\";
/// Unambiguous letters and digits of pairing codes.
const CODE_ALPHABET: &[u8] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

/// The `/help` text.
/// The bot's command menu (`setMyCommands`), in the interface language.
pub fn bot_commands(lang: Lang) -> Value {
    let c = |cmd: &str, key: &'static str| json!({"command": cmd, "description": t(lang, key)});
    json!([
        c("chat", "telegram.cmd.chat"),
        c("capture", "telegram.cmd.capture"),
        c("inbox", "telegram.cmd.inbox"),
        c("brief", "telegram.cmd.brief"),
        c("stop", "telegram.cmd.stop"),
        c("help", "telegram.cmd.help"),
    ])
}

pub fn help(lang: Lang) -> &'static str {
    t(lang, "telegram.help")
}

/// How the poller reaches the Bot API and the token.
#[derive(Clone)]
pub struct Config {
    /// Base URL of the Bot API (a mock server in tests).
    pub api_base: String,
    /// Where the token (account [`ACCOUNT`]) is read.
    pub secrets: Arc<dyn SecretStore>,
    /// `timeout` of `getUpdates` (long poll), seconds.
    pub poll_timeout_s: u64,
    pub backoff_min: Duration,
    pub backoff_max: Duration,
    /// How often the poller looks again while it is off or has no token.
    pub idle_recheck: Duration,
}

impl Config {
    /// No token and no reachable API (the default of [`crate::Options`]).
    pub fn offline() -> Config {
        Config {
            api_base: "http://127.0.0.1:9".into(),
            secrets: Arc::new(MemoryStore::new()),
            ..Config::system(Arc::new(MemoryStore::new()))
        }
    }

    /// The public Bot API with this secret store.
    pub fn system(secrets: Arc<dyn SecretStore>) -> Config {
        Config {
            api_base: API_BASE.into(),
            secrets,
            poll_timeout_s: 25,
            backoff_min: Duration::from_secs(1),
            backoff_max: Duration::from_secs(60),
            idle_recheck: Duration::from_secs(30),
        }
    }
}

/// Delay before retry `n` (1-based): `min · 2^(n-1)`, at most `max`.
pub fn backoff(n: u32, min: Duration, max: Duration) -> Duration {
    let f = 2u32.saturating_pow(n.saturating_sub(1).min(20));
    min.saturating_mul(f).min(max)
}

// ---- Bot API ----

/// A failed Bot API call. `code` is `None` for network errors.
#[derive(Debug, Clone, PartialEq)]
pub struct ApiError {
    pub code: Option<i64>,
    pub message: String,
    pub retry_after: Option<u64>,
}

impl ApiError {
    fn network(e: reqwest::Error) -> ApiError {
        // the URL holds the token
        ApiError {
            code: None,
            message: e.without_url().to_string(),
            retry_after: None,
        }
    }

    /// The token is wrong or revoked.
    pub fn unauthorized(&self) -> bool {
        matches!(self.code, Some(401 | 404))
    }

    pub(crate) fn bad_markup(&self) -> bool {
        self.code == Some(400) && self.message.contains("can't parse entities")
    }

    fn not_modified(&self) -> bool {
        self.code == Some(400) && self.message.contains("message is not modified")
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.code {
            Some(401 | 404) => write!(
                f,
                "the bot token was rejected ({}); store a new one: lh secret set telegram",
                self.message
            ),
            Some(c) => write!(f, "Telegram answered {c}: {}", self.message),
            None => write!(f, "cannot reach Telegram: {}", self.message),
        }
    }
}

#[derive(Deserialize)]
struct Envelope<T> {
    ok: bool,
    result: Option<T>,
    description: Option<String>,
    error_code: Option<i64>,
    parameters: Option<EnvelopeParams>,
}

#[derive(Deserialize)]
struct EnvelopeParams {
    retry_after: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Update {
    pub update_id: i64,
    pub message: Option<Message>,
    /// A press on an inline keyboard button (tool approvals; spec: telegram-chat).
    pub callback_query: Option<CallbackQuery>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CallbackQuery {
    pub id: String,
    pub from: User,
    /// The message with the keyboard (absent when it is too old).
    pub message: Option<Message>,
    pub data: Option<String>,
}

#[derive(Deserialize)]
struct Sent {
    message_id: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Message {
    pub message_id: i64,
    pub chat: Chat,
    pub from: Option<User>,
    pub text: Option<String>,
    pub caption: Option<String>,
    /// A voice note (change add-telegram-voice).
    pub voice: Option<VoiceNote>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Chat {
    pub id: i64,
    #[serde(rename = "type", default)]
    pub kind: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct User {
    pub id: i64,
    pub username: Option<String>,
    pub first_name: Option<String>,
}

#[derive(Deserialize)]
struct Me {
    id: i64,
    username: Option<String>,
}

/// The result of a Bot API answer with HTTP status `status`.
fn envelope<T: DeserializeOwned>(status: i64, text: &str) -> Result<T, ApiError> {
    let env: Envelope<T> = serde_json::from_str(text).map_err(|e| ApiError {
        code: Some(status),
        message: format!("unreadable answer: {e}"),
        retry_after: None,
    })?;
    match (env.ok, env.result) {
        (true, Some(v)) => Ok(v),
        _ => Err(ApiError {
            code: Some(env.error_code.unwrap_or(status)),
            message: env.description.unwrap_or_else(|| "no description".into()),
            retry_after: env.parameters.and_then(|p| p.retry_after),
        }),
    }
}

/// A thin Bot API client.
pub struct BotApi {
    http: reqwest::Client,
    base: String,
}

impl BotApi {
    pub fn new(base: &str) -> BotApi {
        // reqwest is built without a default rustls provider
        lh_models::init_tls();
        BotApi {
            http: reqwest::Client::new(),
            base: base.trim_end_matches('/').to_string(),
        }
    }

    async fn call<T: DeserializeOwned>(
        &self,
        token: &str,
        method: &str,
        body: &Value,
        timeout: Duration,
    ) -> Result<T, ApiError> {
        let url = format!("{}/bot{token}/{method}", self.base);
        let r = self
            .http
            .post(url)
            .timeout(timeout)
            .json(body)
            .send()
            .await
            .map_err(ApiError::network)?;
        let status = r.status().as_u16() as i64;
        let text = r.text().await.map_err(ApiError::network)?;
        envelope(status, &text)
    }

    pub async fn get_me(&self, token: &str) -> Result<TelegramBot, ApiError> {
        let me: Me = self.call(token, "getMe", &json!({}), CALL_TIMEOUT).await?;
        Ok(TelegramBot {
            id: me.id,
            username: me.username.unwrap_or_default(),
        })
    }

    pub async fn get_updates(
        &self,
        token: &str,
        offset: i64,
        timeout_s: u64,
    ) -> Result<Vec<Update>, ApiError> {
        let body = json!({
            "offset": offset,
            "timeout": timeout_s,
            "allowed_updates": ["message", "callback_query"],
        });
        self.call(
            token,
            "getUpdates",
            &body,
            Duration::from_secs(timeout_s + 10),
        )
        .await
    }

    pub async fn send_message(
        &self,
        token: &str,
        chat_id: i64,
        text: &str,
        markdown: bool,
        reply_to: Option<i64>,
    ) -> Result<(), ApiError> {
        self.send(token, chat_id, text, markdown, reply_to, None)
            .await
            .map(|_| ())
    }

    /// `setMyCommands`: the command menu shown when the user types «/» (change
    /// telegram-ux-p1).
    pub async fn set_commands(&self, token: &str, lang: Lang) -> Result<(), ApiError> {
        let body = json!({ "commands": bot_commands(lang) });
        self.call::<bool>(token, "setMyCommands", &body, CALL_TIMEOUT)
            .await
            .map(|_| ())
    }

    /// `sendMessage` with an optional inline keyboard; the new message's id.
    pub async fn send(
        &self,
        token: &str,
        chat_id: i64,
        text: &str,
        markdown: bool,
        reply_to: Option<i64>,
        keyboard: Option<&Value>,
    ) -> Result<i64, ApiError> {
        let mut body = json!({"chat_id": chat_id, "text": text});
        if markdown {
            body["parse_mode"] = json!("MarkdownV2");
        }
        if let Some(id) = reply_to {
            body["reply_parameters"] =
                json!({"message_id": id, "allow_sending_without_reply": true});
        }
        if let Some(k) = keyboard {
            body["reply_markup"] = k.clone();
        }
        self.call::<Sent>(token, "sendMessage", &body, CALL_TIMEOUT)
            .await
            .map(|m| m.message_id)
    }

    /// `editMessageText`; without `keyboard` an inline keyboard is removed. "Not modified" is
    /// not an error.
    pub async fn edit(
        &self,
        token: &str,
        chat_id: i64,
        message_id: i64,
        text: &str,
        markdown: bool,
        keyboard: Option<&Value>,
    ) -> Result<(), ApiError> {
        let mut body = json!({"chat_id": chat_id, "message_id": message_id, "text": text});
        if markdown {
            body["parse_mode"] = json!("MarkdownV2");
        }
        if let Some(k) = keyboard {
            body["reply_markup"] = k.clone();
        }
        match self
            .call::<Value>(token, "editMessageText", &body, CALL_TIMEOUT)
            .await
        {
            Err(e) if e.not_modified() => Ok(()),
            r => r.map(|_| ()),
        }
    }

    /// `answerCallbackQuery` (stops the button's spinner; `text` is a short toast).
    pub async fn answer_callback(&self, token: &str, id: &str, text: &str) -> Result<(), ApiError> {
        let body = json!({"callback_query_id": id, "text": text});
        self.call::<Value>(token, "answerCallbackQuery", &body, CALL_TIMEOUT)
            .await
            .map(|_| ())
    }

    /// `sendChatAction` `typing`.
    pub async fn typing(&self, token: &str, chat_id: i64) -> Result<(), ApiError> {
        let body = json!({"chat_id": chat_id, "action": "typing"});
        self.call::<Value>(token, "sendChatAction", &body, CALL_TIMEOUT)
            .await
            .map(|_| ())
    }
}

// ---- texts (pure) ----

/// Escape every MarkdownV2 special character.
pub fn escape_md2(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        if MD2_SPECIAL.contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

pub(crate) fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Cut a raw line into pieces whose escaped form has at most `limit` UTF-16 units.
pub(crate) fn cut_line(line: &str, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut n = 0;
    for c in line.chars() {
        let w = c.len_utf16() * if MD2_SPECIAL.contains(c) { 2 } else { 1 };
        if n + w > limit && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
            n = 0;
        }
        cur.push(c);
        n += w;
    }
    out.push(cur);
    out
}

/// A text as messages: `(MarkdownV2, plain)` pairs, each at most `limit` UTF-16 units, cut at
/// line breaks (a longer line at character boundaries). The first line is bold.
pub fn md2_chunks(text: &str, limit: usize) -> Vec<(String, String)> {
    let mut lines: Vec<(String, String)> = Vec::new();
    for (i, line) in text.split('\n').enumerate() {
        let esc = escape_md2(line);
        if i == 0 && !line.trim().is_empty() && utf16_len(&esc) + 2 <= limit {
            lines.push((format!("*{esc}*"), line.to_string()));
        } else if utf16_len(&esc) <= limit {
            lines.push((esc, line.to_string()));
        } else {
            for p in cut_line(line, limit) {
                lines.push((escape_md2(&p), p));
            }
        }
    }
    let mut out: Vec<(String, String)> = Vec::new();
    let mut cur: Option<(String, String)> = None;
    for (md, plain) in lines {
        cur = match cur {
            None => Some((md, plain)),
            Some((m, p)) if utf16_len(&m) + 1 + utf16_len(&md) <= limit => {
                Some((format!("{m}\n{md}"), format!("{p}\n{plain}")))
            }
            Some(done) => {
                out.push(done);
                Some((md, plain))
            }
        };
    }
    out.extend(cur);
    // a chunk of only blank lines is not sent (Telegram refuses empty messages)
    out.retain(|(_, p)| !p.trim().is_empty());
    out
}

/// First line of `s`, at most `max` characters, `…` when cut.
pub fn quote(s: &str, max: usize) -> String {
    let line = s.trim().lines().next().unwrap_or("");
    let mut out: String = line.chars().take(max).collect();
    if line.chars().count() > max || s.trim().lines().nth(1).is_some() {
        out.push('…');
    }
    out
}

fn due_note(it: &InboxItem, lang: Lang) -> String {
    match &it.suggested_due {
        Some(s) => match (&s.display, s.candidates.is_empty()) {
            (Some(d), _) => tr!(lang, "telegram.due", date = d),
            (None, false) => t(lang, "telegram.due_later").to_string(),
            (None, true) => String::new(),
        },
        None => String::new(),
    }
}

/// The answer to a capture.
pub fn capture_reply(it: &InboxItem, module_on: bool, lang: Lang) -> String {
    let q = quote(&it.text, QUOTE_CHARS);
    if module_on {
        tr!(
            lang,
            "telegram.captured",
            text = q,
            due = due_note(it, lang)
        )
    } else {
        tr!(lang, "telegram.captured_note", text = q)
    }
}

/// The answer to `/inbox`.
pub fn inbox_reply(items: &[InboxItem], lang: Lang) -> String {
    if items.is_empty() {
        return t(lang, "telegram.inbox_empty").into();
    }
    let mut out = vec![tr!(lang, "telegram.inbox_head", n = items.len())];
    for (i, it) in items.iter().take(INBOX_LINES).enumerate() {
        out.push(format!(
            "{}. {}{}",
            i + 1,
            quote(&it.text, QUOTE_CHARS),
            due_note(it, lang)
        ));
    }
    if items.len() > INBOX_LINES {
        out.push(tr!(lang, "telegram.more", n = items.len() - INBOX_LINES));
    }
    out.join("\n")
}

/// `/command@bot args` → (`command`, `args`).
pub fn command(text: &str) -> Option<(String, String)> {
    let t = text.trim();
    let rest = t.strip_prefix('/')?;
    let (head, args) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
    let name = head.split('@').next().unwrap_or("").to_lowercase();
    if name.is_empty() {
        return None;
    }
    Some((name, args.trim().to_string()))
}

// ---- pairing ----

struct Pairing {
    code: String,
    expires: Instant,
    tries: u32,
}

/// A new pairing code.
pub fn new_code() -> String {
    use ring::rand::SecureRandom;
    let rng = ring::rand::SystemRandom::new();
    let n = CODE_ALPHABET.len();
    let cap = (256 / n * n) as u8;
    let mut out = String::with_capacity(CODE_LEN);
    while out.len() < CODE_LEN {
        let mut b = [0u8; 16];
        rng.fill(&mut b).expect("system random");
        for x in b {
            if x < cap && out.len() < CODE_LEN {
                out.push(CODE_ALPHABET[x as usize % n] as char);
            }
        }
    }
    out
}

#[derive(Debug, PartialEq)]
enum CodeCheck {
    Match,
    Wrong,
    None,
}

fn check_code(p: &mut Option<Pairing>, given: &str, now: Instant) -> CodeCheck {
    let Some(cur) = p.as_mut() else {
        return CodeCheck::None;
    };
    if now >= cur.expires {
        *p = None;
        return CodeCheck::None;
    }
    if given.trim().eq_ignore_ascii_case(&cur.code) {
        *p = None;
        return CodeCheck::Match;
    }
    cur.tries += 1;
    if cur.tries >= CODE_TRIES {
        *p = None;
    }
    CodeCheck::Wrong
}

// ---- the bot ----

/// Refusals of the Telegram API routes.
#[derive(Debug, Clone, PartialEq)]
pub enum TelegramError {
    /// 409: already paired, not paired, no token.
    Conflict(String),
    /// 502: the Bot API failed.
    Upstream(String),
    Internal(String),
}

impl std::fmt::Display for TelegramError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TelegramError::Conflict(m)
            | TelegramError::Upstream(m)
            | TelegramError::Internal(m) => f.write_str(m),
        }
    }
}

/// The poller, the owner, pairing and sending.
pub struct Telegram {
    cfg: Config,
    api: BotApi,
    store: Store,
    settings: Settings,
    inbox: Arc<Inbox>,
    /// Weak: briefs hold the bot through [`TelegramChannel`].
    briefs: OnceLock<Weak<Briefs>>,
    /// The agent loop for chat messages (spec: telegram-chat; set once by the daemon). Weak:
    /// threads hold the bot through tools (reminders → [`TelegramChannel`]).
    threads: OnceLock<Weak<Threads>>,
    /// Approvals shown as inline keyboards.
    chat: chat::ChatState,
    /// Speech recognition for voice messages and the voice of replies (set once by the
    /// daemon; change add-telegram-voice).
    voice: OnceLock<Weak<crate::voice::Voice>>,
    speaker: OnceLock<Weak<Speaker>>,
    /// Texts the «Ответить голосом» buttons can read.
    speakable: Mutex<voice::Speakable>,
    /// The token read last and when (a missing one is asked for again after a minute).
    token: Mutex<Option<(Option<String>, Instant)>>,
    pairing: Mutex<Option<Pairing>>,
    polling: AtomicBool,
    last_error: Mutex<Option<String>>,
    cancel: CancellationToken,
}

impl Telegram {
    pub fn new(cfg: Config, store: Store, settings: Settings, inbox: Arc<Inbox>) -> Telegram {
        Telegram {
            api: BotApi::new(&cfg.api_base),
            cfg,
            store,
            settings,
            inbox,
            briefs: OnceLock::new(),
            threads: OnceLock::new(),
            chat: chat::ChatState::default(),
            voice: OnceLock::new(),
            speaker: OnceLock::new(),
            speakable: Mutex::new(voice::Speakable::default()),
            token: Mutex::new(None),
            pairing: Mutex::new(None),
            polling: AtomicBool::new(false),
            last_error: Mutex::new(None),
            cancel: CancellationToken::new(),
        }
    }

    /// Briefs are built after the bot (they send through it).
    pub fn set_briefs(&self, b: &Arc<Briefs>) {
        let _ = self.briefs.set(Arc::downgrade(b));
    }

    /// The agent loop for chat from Telegram (set once; later calls are ignored).
    pub fn set_threads(&self, t: &Arc<Threads>) {
        let _ = self.threads.set(Arc::downgrade(t));
    }

    /// Recognition of voice messages and the voice of replies (set once).
    pub fn set_voice(&self, v: &Arc<crate::voice::Voice>, s: &Arc<Speaker>) {
        let _ = self.voice.set(Arc::downgrade(v));
        let _ = self.speaker.set(Arc::downgrade(s));
    }

    fn voice(&self) -> Option<Arc<crate::voice::Voice>> {
        self.voice.get().and_then(Weak::upgrade)
    }

    fn speaker(&self) -> Option<Arc<Speaker>> {
        self.speaker.get().and_then(Weak::upgrade)
    }

    fn threads(&self) -> Option<Arc<Threads>> {
        self.threads.get().and_then(Weak::upgrade)
    }

    fn enabled(&self) -> bool {
        self.settings.current().telegram.enabled
    }

    /// `ui.language`: the language of the bot's replies.
    pub fn lang(&self) -> Lang {
        self.settings.lang()
    }

    /// The bot token (cached).
    async fn token(&self) -> Option<String> {
        if let Some((t, at)) = self.token.lock().expect("token").clone()
            && (t.is_some() || at.elapsed() < TOKEN_RECHECK)
        {
            return t;
        }
        let secrets = self.cfg.secrets.clone();
        let read = tokio::task::spawn_blocking(move || secrets.get(ACCOUNT))
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r.map_err(|e| e.to_string()));
        let t = match read {
            Ok(t) => t.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
            Err(e) => {
                tracing::warn!("telegram: cannot read the bot token: {e}");
                None
            }
        };
        *self.token.lock().expect("token") = Some((t.clone(), Instant::now()));
        t
    }

    fn forget_token(&self) {
        *self.token.lock().expect("token") = None;
    }

    /// The daemon's secret store (the one holding the bot token; `main` passes the OS store).
    pub fn secrets(&self) -> Arc<dyn SecretStore> {
        self.cfg.secrets.clone()
    }

    /// A secret was written or deleted through the daemon (spec: daemon-secrets): the next
    /// poll reads the token again when it was this one.
    pub fn secret_changed(&self, account: &str) {
        if account == ACCOUNT {
            self.forget_token();
        }
    }

    async fn owner(&self) -> Option<OwnerRow> {
        match self.store.call(|db| db.telegram_owner()).await {
            Ok(o) => o,
            Err(e) => {
                tracing::error!("telegram: cannot read the owner: {e}");
                None
            }
        }
    }

    fn set_error(&self, e: Option<String>) {
        *self.last_error.lock().expect("last error") = e;
    }

    /// Start the poller (needs a Tokio runtime).
    pub fn spawn(self: &Arc<Self>) {
        let me = self.clone();
        tokio::spawn(async move { me.run().await });
    }

    /// Stop the poller (the pending long poll is dropped).
    pub fn stop(&self) {
        self.cancel.cancel();
    }

    async fn run(self: Arc<Self>) {
        let mut changes = self.settings.subscribe();
        let mut failures = 0u32;
        let mut offset = self
            .store
            .call(|db| db.telegram_offset())
            .await
            .unwrap_or(0);
        loop {
            if self.cancel.is_cancelled() {
                break;
            }
            let token = if self.enabled() {
                self.token().await
            } else {
                None
            };
            let Some(token) = token else {
                self.polling.store(false, Ordering::SeqCst);
                tokio::select! {
                    _ = self.cancel.cancelled() => break,
                    _ = changes.recv() => {}
                    _ = tokio::time::sleep(self.cfg.idle_recheck) => {}
                }
                continue;
            };
            if !self.polling.swap(true, Ordering::SeqCst) {
                tracing::info!("telegram: polling started");
                // the command menu; best effort, the bot works without it
                if let Err(e) = self.api.set_commands(&token, self.lang()).await {
                    tracing::warn!("telegram: setMyCommands failed: {e}");
                }
            }
            let got = tokio::select! {
                _ = self.cancel.cancelled() => break,
                r = self.api.get_updates(&token, offset, self.cfg.poll_timeout_s) => r,
            };
            match got {
                Ok(updates) => {
                    if failures > 0 {
                        tracing::info!("telegram: polling recovered after {failures} failures");
                    }
                    failures = 0;
                    self.set_error(None);
                    for u in updates {
                        if u.update_id < offset {
                            continue;
                        }
                        let id = u.update_id;
                        self.handle(&token, u).await;
                        offset = id + 1;
                        if let Err(e) = self
                            .store
                            .call(move |db| db.set_telegram_offset(offset))
                            .await
                        {
                            tracing::error!("telegram: cannot store the offset: {e}");
                        }
                    }
                }
                Err(e) => {
                    failures += 1;
                    tracing::warn!("telegram: getUpdates failed: {e}");
                    self.set_error(Some(e.to_string()));
                    let wait = if e.unauthorized() {
                        self.forget_token();
                        self.cfg.backoff_max
                    } else {
                        let b = backoff(failures, self.cfg.backoff_min, self.cfg.backoff_max);
                        b.max(Duration::from_secs(e.retry_after.unwrap_or(0)))
                    };
                    tokio::select! {
                        _ = self.cancel.cancelled() => break,
                        _ = tokio::time::sleep(wait) => {}
                    }
                }
            }
        }
        self.polling.store(false, Ordering::SeqCst);
        tracing::info!("telegram: polling stopped");
    }

    async fn reply(&self, token: &str, chat: i64, text: &str, to: Option<i64>) {
        if let Err(e) = self.api.send_message(token, chat, text, false, to).await {
            tracing::warn!("telegram: reply failed: {e}");
        }
    }

    async fn handle(self: &Arc<Self>, token: &str, u: Update) {
        if let Some(q) = u.callback_query {
            return self.callback(token, u.update_id, q).await;
        }
        let Some(m) = u.message else {
            return;
        };
        let owner = self.owner().await;
        if owner.as_ref().is_some_and(|o| o.chat_id == m.chat.id) {
            return self.from_owner(token, m).await;
        }
        let text = m.text.as_deref().unwrap_or("");
        if owner.is_none()
            && m.chat.kind == "private"
            && let Some((cmd, code)) = command(text)
            && cmd == "start"
            && !code.is_empty()
        {
            let check = check_code(
                &mut self.pairing.lock().expect("pairing"),
                &code,
                Instant::now(),
            );
            match check {
                CodeCheck::Match => {
                    let name = m
                        .from
                        .as_ref()
                        .and_then(|f| {
                            f.username
                                .as_ref()
                                .map(|u| format!("@{u}"))
                                .or_else(|| f.first_name.clone())
                        })
                        .unwrap_or_else(|| m.chat.id.to_string());
                    let chat = m.chat.id;
                    match self
                        .store
                        .call(move |db| db.set_telegram_owner(chat, &name))
                        .await
                    {
                        Ok(_) => {
                            tracing::info!(chat, "telegram: paired with the owner chat");
                            let lang = self.lang();
                            let hello = format!(
                                "{}\n\n{}",
                                t(lang, "telegram.paired"),
                                t(lang, "telegram.greeting")
                            );
                            self.reply(token, chat, &hello, None).await;
                        }
                        Err(e) => tracing::error!("telegram: cannot store the owner: {e}"),
                    }
                    return;
                }
                CodeCheck::Wrong => {
                    tracing::info!(
                        chat = m.chat.id,
                        update = u.update_id,
                        "telegram: wrong pairing code"
                    );
                    self.reply(
                        token,
                        m.chat.id,
                        t(self.lang(), "telegram.wrong_code"),
                        None,
                    )
                    .await;
                    return;
                }
                CodeCheck::None => {}
            }
        }
        tracing::info!(
            chat = m.chat.id,
            update = u.update_id,
            "telegram: update from a foreign chat ignored"
        );
    }

    async fn from_owner(self: &Arc<Self>, token: &str, m: Message) {
        let chat = m.chat.id;
        if let Some(note) = m.voice.clone() {
            return self.start_voice(token, chat, m.message_id, note);
        }
        let text = m.text.clone().or(m.caption.clone()).unwrap_or_default();
        if text.trim().is_empty() {
            return self
                .reply(
                    token,
                    chat,
                    t(self.lang(), "telegram.text_only"),
                    Some(m.message_id),
                )
                .await;
        }
        if let Some((cmd, args)) = command(&text) {
            match cmd.as_str() {
                "inbox" => {
                    let r = match self.inbox.list(Some("inbox")).await {
                        Ok(items) => inbox_reply(&items, self.lang()),
                        Err(e) => {
                            tracing::error!("telegram: /inbox: {e}");
                            t(self.lang(), "telegram.inbox_failed").to_string()
                        }
                    };
                    self.reply(token, chat, &r, None).await;
                }
                "brief" => {
                    // a brief may wait for the model; captures must not
                    let me = self.clone();
                    let token = token.to_string();
                    tokio::spawn(async move {
                        let (text, brief) = me.brief_text().await;
                        let kb = if brief { me.voice_button(&text) } else { None };
                        if let Err(e) = me.send_text(&token, chat, &text, kb.as_ref()).await {
                            tracing::warn!("telegram: /brief reply failed: {e}");
                        }
                    });
                }
                "chat" => self.chat_mode_command(token, chat, &args).await,
                "stop" => self.stop_command(token, chat).await,
                "capture" if !args.trim().is_empty() => {
                    self.capture(token, chat, m.message_id, args).await;
                }
                "capture" => {
                    self.reply(token, chat, t(self.lang(), "telegram.capture_usage"), None)
                        .await;
                }
                _ => self.reply(token, chat, help(self.lang()), None).await,
            }
            return;
        }
        // «?» asks the assistant once; in chat mode every message does (spec: telegram-chat)
        if let Some(q) = chat::question(&text) {
            if q.is_empty() {
                return self
                    .reply(token, chat, t(self.lang(), "telegram.ask_empty"), None)
                    .await;
            }
            return self.start_chat(token, chat, m.message_id, q.to_string());
        }
        if self.chat_mode().await {
            return self.start_chat(token, chat, m.message_id, text);
        }
        self.capture(token, chat, m.message_id, text).await;
    }

    /// Store a text in the Inbox and answer with what was stored.
    async fn capture(&self, token: &str, chat: i64, message_id: i64, text: String) {
        self.capture_from(token, chat, message_id, text, false)
            .await
    }

    /// [`Self::capture`]; a dictated text (`voice`) is stored with the reference
    /// `voice:<message id>` and its reply carries «(голос)».
    async fn capture_from(
        &self,
        token: &str,
        chat: i64,
        message_id: i64,
        text: String,
        voice: bool,
    ) {
        let too_long = text.trim().chars().count() > crate::inbox::MAX_TEXT_CHARS;
        let reference = if voice {
            format!("voice:{message_id}")
        } else {
            message_id.to_string()
        };
        let r = self
            .inbox
            .capture(Capture {
                text,
                channel: CHANNEL.into(),
                reference: Some(reference),
                attachments: vec![],
            })
            .await;
        let mut keyboard = None;
        let answer = match r {
            Ok(it) => {
                // a question captured by mistake: one press sends it to the assistant
                if chat::looks_like_question(&it.text) {
                    keyboard = Some(chat::question_keyboard(&it.id, self.lang()));
                }
                let r = capture_reply(&it, self.inbox.module_enabled(), self.lang());
                if voice {
                    mark_voice(&r, self.lang())
                } else {
                    r
                }
            }
            Err(e) => {
                tracing::warn!(message = message_id, "telegram: capture refused: {e}");
                if too_long {
                    tr!(
                        self.lang(),
                        "telegram.too_long",
                        limit = crate::inbox::MAX_TEXT_CHARS
                    )
                } else {
                    t(self.lang(), "telegram.not_saved").to_string()
                }
            }
        };
        if let Err(e) = self
            .api
            .send(
                token,
                chat,
                &answer,
                false,
                Some(message_id),
                keyboard.as_ref(),
            )
            .await
        {
            tracing::warn!("telegram: reply failed: {e}");
        }
    }

    /// The text for `/brief`: a brief built now (stored like any other), so it shows the
    /// calendar and the lists as they are, not as they were at the morning brief. `true` when
    /// it is a brief (not a refusal).
    async fn brief_text(&self) -> (String, bool) {
        let Some(b) = self.briefs.get().and_then(Weak::upgrade) else {
            return (t(self.lang(), "telegram.brief_unavailable").into(), false);
        };
        match b.build(None, "telegram", false).await {
            Ok(brief) => (brief.text, true),
            Err(BriefError::ModuleDisabled) => {
                (t(self.lang(), "telegram.brief_module_off").into(), false)
            }
            Err(e) => {
                tracing::warn!("telegram: /brief: {e}");
                (t(self.lang(), "telegram.brief_failed").into(), false)
            }
        }
    }

    /// Send a long text as MarkdownV2 messages (plain when Telegram rejects the markup);
    /// the number of messages sent. `keyboard` goes under the last message.
    async fn send_text(
        &self,
        token: &str,
        chat: i64,
        text: &str,
        keyboard: Option<&Value>,
    ) -> Result<u32, ApiError> {
        let chunks = md2_chunks(text, MESSAGE_LIMIT);
        let last = chunks.len().saturating_sub(1);
        let mut n = 0;
        for (i, (md, plain)) in chunks.into_iter().enumerate() {
            let kb = if i == last { keyboard } else { None };
            match self.api.send(token, chat, &md, true, None, kb).await {
                Err(e) if e.bad_markup() => {
                    tracing::warn!("telegram: markup rejected, sent as plain text: {e}");
                    self.api.send(token, chat, &plain, false, None, kb).await?;
                }
                r => {
                    r?;
                }
            }
            n += 1;
        }
        Ok(n)
    }

    /// Send a text to the owner (brief, test message).
    pub async fn send_to_owner(&self, text: &str) -> Result<TelegramSent, TelegramError> {
        self.send_to_owner_with(text, false).await
    }

    /// [`Self::send_to_owner`]; with `voice_button` the last message offers «Ответить
    /// голосом» (the morning brief).
    pub async fn send_to_owner_with(
        &self,
        text: &str,
        voice_button: bool,
    ) -> Result<TelegramSent, TelegramError> {
        let Some(owner) = self.owner().await else {
            return Err(TelegramError::Conflict(
                t(self.lang(), "telegram.not_paired").into(),
            ));
        };
        if !self.enabled() {
            return Err(TelegramError::Conflict(
                t(self.lang(), "telegram.off").into(),
            ));
        }
        let Some(token) = self.token().await else {
            return Err(TelegramError::Conflict(
                t(self.lang(), "telegram.no_token").into(),
            ));
        };
        let kb = if voice_button {
            self.voice_button(text)
        } else {
            None
        };
        let n = self
            .send_text(&token, owner.chat_id, text, kb.as_ref())
            .await
            .map_err(|e| {
                if e.unauthorized() {
                    self.forget_token();
                }
                TelegramError::Upstream(e.to_string())
            })?;
        Ok(TelegramSent {
            chat_id: owner.chat_id,
            messages: n,
        })
    }

    /// `GET /v1/telegram`.
    pub async fn status(&self) -> TelegramStatus {
        let token = self.token().await;
        let (bot, bot_error) = match &token {
            None => (None, Some(t(self.lang(), "telegram.no_token").to_string())),
            Some(t) => match self.api.get_me(t).await {
                Ok(b) => (Some(b), None),
                Err(e) => {
                    if e.unauthorized() {
                        self.forget_token();
                    }
                    (None, Some(e.to_string()))
                }
            },
        };
        let owner = self.owner().await.map(|o| TelegramOwner {
            chat_id: o.chat_id,
            name: o.name,
            paired_at: o.paired_at,
        });
        let pairing_pending = self
            .pairing
            .lock()
            .expect("pairing")
            .as_ref()
            .is_some_and(|p| Instant::now() < p.expires);
        TelegramStatus {
            enabled: self.enabled(),
            token_set: token.is_some(),
            bot,
            bot_error,
            paired: owner.is_some(),
            owner,
            pairing_pending,
            polling: self.polling.load(Ordering::SeqCst),
            last_error: self.last_error.lock().expect("last error").clone(),
        }
    }

    /// `POST /v1/telegram/pair`: a new code; turns `telegram.enabled` on.
    pub async fn pair(&self) -> Result<TelegramPairing, TelegramError> {
        if let Some(o) = self.owner().await {
            return Err(TelegramError::Conflict(format!(
                "Telegram is already paired with {} (chat {}); run lh telegram unpair first",
                o.name, o.chat_id
            )));
        }
        if !self.enabled() {
            self.settings
                .patch(&json!({"telegram": {"enabled": true}}), &|_| Ok(()))
                .map_err(|e| TelegramError::Internal(format!("cannot turn Telegram on: {e}")))?;
        }
        let code = new_code();
        *self.pairing.lock().expect("pairing") = Some(Pairing {
            code: code.clone(),
            expires: Instant::now() + CODE_TTL,
            tries: 0,
        });
        let expires_at = (jiff::Timestamp::now()
            + jiff::SignedDuration::from_secs(CODE_TTL.as_secs() as i64))
        .to_string();
        let bot_username = match self.token().await {
            Some(t) => self.api.get_me(&t).await.ok().map(|b| b.username),
            None => None,
        }
        .filter(|u| !u.is_empty());
        Ok(TelegramPairing {
            code,
            expires_at,
            bot_username,
        })
    }

    /// `DELETE /v1/telegram/owner`: whether someone was paired.
    pub async fn unpair(&self) -> Result<bool, TelegramError> {
        let r = self
            .store
            .call(|db| db.delete_telegram_owner())
            .await
            .map_err(|e| TelegramError::Internal(e.to_string()))?;
        if r {
            tracing::info!("telegram: unpaired");
        }
        Ok(r)
    }
}

/// The Telegram sender of briefs (spec: telegram-bot, "Brief delivery to Telegram").
pub struct TelegramChannel(pub Arc<Telegram>);

impl BriefChannel for TelegramChannel {
    fn send<'a>(&'a self, brief: &'a Brief) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.0
                .send_to_owner_with(&brief.text, true)
                .await
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
    }

    fn send_text<'a>(&'a self, text: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.0
                .send_to_owner(text)
                .await
                .map(|_| ())
                .map_err(|e| e.to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lh_proto::{InboxSource, SuggestedDate};

    #[test]
    fn markdown_v2_escapes_every_special_character() {
        let all = "_*[]()~`>#+-=|{}.!\\";
        let esc = escape_md2(all);
        let mut it = esc.chars();
        for c in all.chars() {
            assert_eq!(it.next(), Some('\\'), "{esc}");
            assert_eq!(it.next(), Some(c), "{esc}");
        }
        assert_eq!(escape_md2("Сводка на 1 декабря."), "Сводка на 1 декабря\\.");
        let chunks = md2_chunks("Сводка.\n• 10:00–11:00 Планёрка (Офис)", MESSAGE_LIMIT);
        assert_eq!(
            chunks[0].0,
            "*Сводка\\.*\n• 10:00–11:00 Планёрка \\(Офис\\)"
        );
    }

    #[test]
    fn split_keeps_lines_and_limit() {
        let lines: Vec<String> = (0..400)
            .map(|i| format!("• Дело номер {i} (контекст)."))
            .collect();
        let text = lines.join("\n");
        let chunks = md2_chunks(&text, MESSAGE_LIMIT);
        assert!(chunks.len() > 1);
        for (md, _) in &chunks {
            assert!(utf16_len(md) <= MESSAGE_LIMIT);
        }
        let back: Vec<&str> = chunks.iter().map(|(_, p)| p.as_str()).collect();
        assert_eq!(back.join("\n"), text);
        // a single long line is cut at characters
        let long = "ж.".repeat(5000);
        let c = md2_chunks(&long, 100);
        assert!(c.iter().all(|(m, _)| utf16_len(m) <= 100));
        assert_eq!(c.iter().map(|(_, p)| p.as_str()).collect::<String>(), long);
        // emoji count as two UTF-16 units
        let e = md2_chunks(&"😀".repeat(60), 100);
        assert!(e.iter().all(|(m, _)| utf16_len(m) <= 100));
    }

    #[test]
    fn backoff_doubles_and_caps() {
        let (a, b) = (Duration::from_secs(1), Duration::from_secs(60));
        let got: Vec<u64> = (1..=8).map(|n| backoff(n, a, b).as_secs()).collect();
        assert_eq!(got, [1, 2, 4, 8, 16, 32, 60, 60]);
        assert_eq!(backoff(1000, a, b), b);
    }

    #[test]
    fn pairing_code_alphabet_and_tries() {
        let c = new_code();
        assert_eq!(c.len(), CODE_LEN);
        assert!(c.bytes().all(|b| CODE_ALPHABET.contains(&b)), "{c}");
        assert_ne!(new_code(), new_code());
        let now = Instant::now();
        let mut p = Some(Pairing {
            code: "ABCD2345".into(),
            expires: now + CODE_TTL,
            tries: 0,
        });
        assert_eq!(check_code(&mut p, "abcd2345", now), CodeCheck::Match);
        assert_eq!(
            check_code(&mut p, "ABCD2345", now),
            CodeCheck::None,
            "single use"
        );
        let mut p = Some(Pairing {
            code: "ABCD2345".into(),
            expires: now + CODE_TTL,
            tries: 0,
        });
        for _ in 0..CODE_TRIES {
            assert_eq!(check_code(&mut p, "WRONG", now), CodeCheck::Wrong);
        }
        assert_eq!(
            check_code(&mut p, "ABCD2345", now),
            CodeCheck::None,
            "void after 5 tries"
        );
        let mut p = Some(Pairing {
            code: "ABCD2345".into(),
            expires: now,
            tries: 0,
        });
        assert_eq!(
            check_code(&mut p, "ABCD2345", now),
            CodeCheck::None,
            "expired"
        );
    }

    fn item(text: &str, due: Option<SuggestedDate>) -> InboxItem {
        InboxItem {
            id: "1".into(),
            text: text.into(),
            status: "inbox".into(),
            source: InboxSource {
                channel: "telegram".into(),
                reference: Some("5".into()),
            },
            created_at: String::new(),
            updated_at: String::new(),
            attachments: vec![],
            suggested_due: due,
            uncovered: None,
        }
    }

    #[test]
    fn capture_reply_texts() {
        let d = SuggestedDate {
            text: "до пятницы".into(),
            value: Some("2026-12-04".into()),
            display: Some("пт, 4 декабря".into()),
            ..SuggestedDate::default()
        };
        assert_eq!(
            capture_reply(
                &item("купить подарок маме до пятницы", Some(d.clone())),
                true,
                Lang::Ru
            ),
            "Во «Входящих»: купить подарок маме до пятницы (срок: пт, 4 декабря)"
        );
        assert_eq!(
            capture_reply(&item("позвонить", None), true, Lang::Ru),
            "Во «Входящих»: позвонить"
        );
        let amb = SuggestedDate {
            candidates: vec!["a".into(), "b".into()],
            ..SuggestedDate::default()
        };
        assert!(
            capture_reply(&item("x", Some(amb)), true, Lang::Ru)
                .ends_with("(срок уточню при разборе)")
        );
        let off = capture_reply(&item("позвонить Олегу", None), false, Lang::Ru);
        assert!(
            off.contains("заметка") && off.contains("Настройки → Модули"),
            "{off}"
        );
        let long = "а".repeat(100) + "\nвторая строка";
        assert_eq!(quote(&long, 80).chars().count(), 81);
        let items: Vec<InboxItem> = (0..25).map(|i| item(&format!("дело {i}"), None)).collect();
        let r = inbox_reply(&items, Lang::Ru);
        assert!(
            r.starts_with("Во «Входящих» 25:")
                && r.contains("20. дело 19")
                && r.ends_with("…и ещё 5"),
            "{r}"
        );
        assert_eq!(inbox_reply(&[], Lang::Ru), "Во «Входящих» пусто.");
        // English replies (ui.language: en)
        assert_eq!(
            capture_reply(&item("buy a gift", Some(d)), true, Lang::En),
            "In the Inbox: buy a gift (due: пт, 4 декабря)"
        );
        assert!(
            capture_reply(&item("call Oleg", None), false, Lang::En).starts_with(
                "Saved as a note: call Oleg\nThe «Productivity and goals» module is off"
            )
        );
        assert_eq!(inbox_reply(&[], Lang::En), "The Inbox is empty.");
        assert!(help(Lang::En).contains("/inbox — what is in the Inbox"));
        assert!(help(Lang::Ru).contains("/inbox — что лежит во «Входящих»"));
        assert_eq!(
            command("/start@little_bot ABC"),
            Some(("start".into(), "ABC".into()))
        );
        assert_eq!(command("/Inbox"), Some(("inbox".into(), String::new())));
        assert_eq!(command("купить"), None);
    }
}
