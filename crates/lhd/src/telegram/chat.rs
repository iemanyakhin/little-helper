//! Chat with the assistant from Telegram (spec: telegram-chat; add-telegram-chat design).
//!
//! A message starting with «?», or any message while chat mode is on (`/chat on|off`, stored
//! in `lh.db`), is posted to the day's Telegram thread and runs the same agent loop as the app.
//! The answer streams into one Telegram message edited at most once per [`EDIT_INTERVAL`]
//! (more messages when it grows past the length limit). Tool approvals arrive as inline
//! keyboards; a press resolves the pending approval through [`Threads::approve`], only from
//! the owner's chat. Texts are never logged.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use lh_core::i18n::{Lang, t};
use lh_core::tr;
use lh_proto::{Decision, EventKind, PostMessage};
use serde_json::{Value, json};
use tokio::sync::broadcast::error::RecvError;

use super::{CallbackQuery, MESSAGE_LIMIT, Telegram, cut_line, escape_md2, utf16_len};
use crate::threads::{Live, Threads, ThreadsError};

/// Least time between two edits (or sends) of a streamed answer.
pub const EDIT_INTERVAL: Duration = Duration::from_secs(1);
/// Room kept under the limit for a code fence closed at the end of a part and reopened in the
/// next one.
const FENCE_ROOM: usize = 16;
/// Characters of tool arguments shown in an approval request.
const ARGS_CHARS: usize = 1000;
/// Prefix of approval button data: `ap:<n>:<a|d|t>`.
const CB_PREFIX: &str = "ap:";

/// A message to the assistant: the text after a leading «?» (or «？»), trimmed.
pub fn question(text: &str) -> Option<&str> {
    let t = text.trim_start();
    t.strip_prefix('?')
        .or_else(|| t.strip_prefix('？'))
        .map(str::trim)
}

/// Button data of «Это вопрос — ответить» under a capture: `q:<inbox item id>`.
const CB_QUESTION: &str = "q:";
/// Button data of «Отменить» under a done action: `u:<undo id>`.
const CB_UNDO: &str = "u:";

/// Whether a captured text reads like a question to the assistant (it ends with «?» or starts
/// with a question word), so the capture reply offers to answer it (change telegram-ux-p1).
pub fn looks_like_question(text: &str) -> bool {
    let t = text.trim();
    if t.ends_with('?') || t.ends_with('？') {
        return true;
    }
    let first = lh_memory::fold(t.split_whitespace().next().unwrap_or(""));
    const WORDS: &[&str] = &[
        "что",
        "как",
        "когда",
        "сколько",
        "где",
        "куда",
        "почему",
        "зачем",
        "кто",
        "какой",
        "какая",
        "какое",
        "какие",
        "можно",
        "what",
        "how",
        "when",
        "where",
        "why",
        "who",
        "which",
    ];
    WORDS.contains(&first.trim_matches(|c: char| !c.is_alphanumeric()))
}

/// The keyboard under a capture that looks like a question.
pub fn question_keyboard(item_id: &str, lang: Lang) -> Value {
    json!({"inline_keyboard": [[{
        "text": t(lang, "telegram.answer_question"),
        "callback_data": format!("{CB_QUESTION}{item_id}"),
    }]]})
}

/// The keyboard under a done action that can be undone.
pub fn undo_keyboard(undo_id: &str, lang: Lang) -> Value {
    json!({"inline_keyboard": [[{
        "text": t(lang, "telegram.undo"),
        "callback_data": format!("{CB_UNDO}{undo_id}"),
    }]]})
}

// ---- Markdown → MarkdownV2 (pure) ----

/// Escape what MarkdownV2 requires inside `code` and ```pre``` entities.
fn escape_code(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c == '`' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// One line outside code blocks: `inline code`, **bold** and `# headings` become MarkdownV2
/// entities when they close on the same line; everything else is escaped.
fn inline_md2(line: &str) -> String {
    let trimmed = line.trim_start();
    let hashes = trimmed.chars().take_while(|c| *c == '#').count();
    if (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ') {
        let title = trimmed[hashes..].trim();
        if !title.is_empty() {
            return format!("*{}*", escape_md2(&title.replace("**", "")));
        }
    }
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len() + 8);
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '`'
            && let Some(end) = chars[i + 1..].iter().position(|c| *c == '`')
            && end > 0
        {
            let code: String = chars[i + 1..i + 1 + end].iter().collect();
            out.push('`');
            out.push_str(&escape_code(&code));
            out.push('`');
            i += end + 2;
            continue;
        }
        if chars[i] == '*' && chars.get(i + 1) == Some(&'*') {
            let rest: String = chars[i + 2..].iter().collect();
            if let Some(end) = rest.find("**")
                && !rest[..end].trim().is_empty()
            {
                out.push('*');
                out.push_str(&escape_md2(&rest[..end]));
                out.push('*');
                i += 2 + rest[..end].chars().count() + 2;
                continue;
            }
        }
        let mut b = [0u8; 4];
        out.push_str(&escape_md2(chars[i].encode_utf8(&mut b)));
        i += 1;
    }
    out
}

/// A model's Markdown as MarkdownV2 that Telegram always accepts: fenced code blocks, inline
/// code, bold and headings are kept, everything else is escaped. `in_code` says the text
/// starts inside a code block (a part of a split answer); returns whether it ends inside one
/// (the block is then closed at the end).
pub fn md_to_md2(text: &str, in_code: bool) -> (String, bool) {
    let mut out: Vec<String> = Vec::new();
    let mut code = in_code;
    if code {
        out.push("```".into());
    }
    for line in text.split('\n') {
        if let Some(rest) = line.trim_start().strip_prefix("```") {
            if code {
                out.push("```".into());
            } else {
                let lang: String = rest
                    .trim()
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '+')
                    .collect();
                out.push(format!("```{lang}"));
            }
            code = !code;
        } else if code {
            out.push(escape_code(line));
        } else {
            out.push(inline_md2(line));
        }
    }
    let mut s = out.join("\n");
    if code {
        s.push_str("\n```");
    }
    (s, code)
}

/// The answer with the line «📊 Диаграмма — в приложении» after each complete ```mermaid
/// block (spec: chat-diagrams, "Diagrams in Telegram"); the source stays a code block.
pub fn with_diagram_notes(text: &str, lang: Lang) -> String {
    let mut out: Vec<&str> = Vec::new();
    let mut fence: Option<bool> = None; // Some(is_mermaid) inside a code block
    for line in text.split('\n') {
        out.push(line);
        if let Some(rest) = line.trim_start().strip_prefix("```") {
            match fence {
                None => fence = Some(rest.trim().eq_ignore_ascii_case("mermaid")),
                Some(mermaid) => {
                    fence = None;
                    if mermaid {
                        out.push(t(lang, "telegram.diagram_note"));
                    }
                }
            }
        }
    }
    out.join("\n")
}

/// An answer as messages: `(MarkdownV2, plain)` pairs, each at most the message limit, cut at
/// line breaks (a longer line at character boundaries). A code block cut between two parts is
/// closed and reopened.
pub fn answer_chunks(text: &str) -> Vec<(String, String)> {
    // the escaped length bounds the converted length (entities only remove escapes)
    let limit = MESSAGE_LIMIT - FENCE_ROOM;
    let mut pieces: Vec<String> = Vec::new();
    for line in text.trim_end().split('\n') {
        if utf16_len(&escape_md2(line)) <= limit {
            pieces.push(line.to_string());
        } else {
            pieces.extend(cut_line(line, limit));
        }
    }
    let mut plain: Vec<String> = Vec::new();
    let mut cur: Option<(String, usize)> = None;
    for p in pieces {
        let n = utf16_len(&escape_md2(&p));
        cur = match cur {
            None => Some((p, n)),
            Some((c, m)) if m + 1 + n <= limit => Some((format!("{c}\n{p}"), m + 1 + n)),
            Some((c, _)) => {
                plain.push(c);
                Some((p, n))
            }
        };
    }
    plain.extend(cur.map(|c| c.0));
    let mut out = Vec::new();
    let mut in_code = false;
    for p in plain {
        let (md, code) = md_to_md2(&p, in_code);
        in_code = code;
        if !p.trim().is_empty() {
            out.push((md, p));
        }
    }
    out
}

/// The text of an approval request.
pub fn approval_text(tool: &str, args: &Value, details: Option<&str>, lang: Lang) -> String {
    let what = match details.map(str::trim).filter(|d| !d.is_empty()) {
        Some(d) => d.to_string(),
        None => {
            let a = args.to_string();
            let mut s: String = a.chars().take(ARGS_CHARS).collect();
            if a.chars().count() > ARGS_CHARS {
                s.push('…');
            }
            s
        }
    };
    // the tool's display name, never its internal id (change tool-display-names)
    let title = lh_core::tool_names::title(lang, tool);
    let mut text = tr!(lang, "telegram.approval", tool = title, details = what);
    if utf16_len(&text) > MESSAGE_LIMIT - 200 {
        text = text.chars().take(3000).collect::<String>() + "…";
    }
    text
}

/// The inline keyboard of approval `n`.
pub fn approval_keyboard(n: u64, lang: Lang) -> Value {
    let b = |key: &str, d: &str| json!({"text": t(lang, key), "callback_data": format!("{CB_PREFIX}{n}:{d}")});
    json!({"inline_keyboard": [
        [b("telegram.approve_allow", "a"), b("telegram.approve_deny", "d")],
        [b("telegram.approve_thread", "t")],
    ]})
}

/// Button data → (approval number, decision).
pub fn parse_callback(data: &str) -> Option<(u64, Decision)> {
    let (n, d) = data.strip_prefix(CB_PREFIX)?.split_once(':')?;
    let d = match d {
        "a" => Decision::Allow,
        "d" => Decision::Deny,
        "t" => Decision::AllowThread,
        _ => return None,
    };
    Some((n.parse().ok()?, d))
}

fn decision_note(d: Decision, lang: Lang) -> &'static str {
    match d {
        Decision::Allow | Decision::AllowProject => t(lang, "telegram.approved_allow"),
        Decision::Deny => t(lang, "telegram.approved_deny"),
        Decision::AllowThread => t(lang, "telegram.approved_thread"),
    }
}

/// The reply to a failed turn, by error class.
/// What went wrong and what to do, without codes, paths or commands (change
/// humane-error-texts); the class goes to the daemon log.
pub fn failure_text(class: &str, lang: Lang) -> String {
    lh_core::errors::app_text(lang, class)
}

// ---- state ----

/// An approval shown in the chat.
struct Shown {
    thread_id: String,
    call_id: String,
    chat: i64,
    message_id: i64,
    text: String,
}

/// Approvals shown as inline keyboards, by their number in the button data (call ids may be
/// longer than the 64 bytes Telegram allows). Lost on restart, like pending approvals.
#[derive(Default)]
pub(crate) struct ChatState {
    next: AtomicU64,
    shown: Mutex<HashMap<u64, Shown>>,
}

/// One streamed answer: its committed and live text and the Telegram messages showing it.
struct Stream {
    chat: i64,
    reply_to: i64,
    committed: Vec<String>,
    live: String,
    /// `(message id, MarkdownV2 or plain text last sent)`.
    sent: Vec<(i64, String)>,
    last: Option<Instant>,
    dirty: bool,
}

impl Stream {
    fn text(&self) -> String {
        let mut parts: Vec<&str> = self.committed.iter().map(String::as_str).collect();
        if !self.live.trim().is_empty() {
            parts.push(&self.live);
        }
        parts
            .into_iter()
            .filter(|p| !p.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    /// When the next edit may go out.
    fn next_at(&self) -> Instant {
        self.last
            .map(|l| l + EDIT_INTERVAL)
            .unwrap_or_else(Instant::now)
    }
}

impl Telegram {
    /// Whether chat mode is on.
    pub(super) async fn chat_mode(&self) -> bool {
        self.store
            .call(|db| db.telegram_chat_mode())
            .await
            .unwrap_or_else(|e| {
                tracing::error!("telegram: cannot read the chat mode: {e}");
                false
            })
    }

    /// `/chat on|off` (`/chat` alone turns it on).
    pub(super) async fn chat_mode_command(&self, token: &str, chat: i64, args: &str) {
        let lang = self.lang();
        let on = match args.trim().to_lowercase().as_str() {
            "" | "on" | "вкл" => true,
            "off" | "выкл" => false,
            _ => {
                return self
                    .reply(token, chat, t(lang, "telegram.chat_usage"), None)
                    .await;
            }
        };
        let r = self
            .store
            .call(move |db| db.set_telegram_chat_mode(on))
            .await;
        let text = match r {
            Ok(()) => {
                tracing::info!(on, "telegram: chat mode changed");
                t(
                    lang,
                    if on {
                        "telegram.chat_on"
                    } else {
                        "telegram.chat_off"
                    },
                )
            }
            Err(e) => {
                tracing::error!("telegram: cannot store the chat mode: {e}");
                t(lang, "telegram.chat_error")
            }
        };
        self.reply(token, chat, text, None).await;
    }

    /// `/stop`: stop the answer being written in today's chat thread.
    pub(super) async fn stop_command(&self, token: &str, chat: i64) {
        let lang = self.lang();
        let current = self
            .store
            .call(|db| db.telegram_chat_thread())
            .await
            .ok()
            .flatten();
        let stopped = match (self.threads(), current) {
            (Some(threads), Some((_, id))) => threads.stop(&id).await.unwrap_or(false),
            _ => false,
        };
        let key = if stopped {
            "telegram.stop_done"
        } else {
            "telegram.stop_none"
        };
        self.reply(token, chat, t(lang, key), None).await;
    }

    /// The thread of today's Telegram chat (local date), made on first use each day.
    async fn chat_thread(&self, threads: &Arc<Threads>) -> Result<String, ThreadsError> {
        let today = threads.time().now().date().to_string();
        let stored = self.store.call(|db| db.telegram_chat_thread()).await?;
        if let Some((date, id)) = stored
            && date == today
            && threads.get(&id).await.is_ok()
        {
            return Ok(id);
        }
        let title = tr!(self.lang(), "telegram.chat_thread_title", date = today);
        let thread = threads.create(Some(title)).await?;
        let (d, id) = (today.clone(), thread.id.clone());
        self.store
            .call(move |db| db.set_telegram_chat_thread(&d, &id))
            .await?;
        tracing::info!(thread = %thread.id, "telegram: chat thread for {today}");
        Ok(thread.id)
    }

    /// Answer a message with the assistant in the background (the poller keeps serving
    /// captures and approval buttons meanwhile).
    pub(super) fn start_chat(
        self: &Arc<Self>,
        token: &str,
        chat: i64,
        message_id: i64,
        text: String,
    ) {
        let me = self.clone();
        let token = token.to_string();
        tracing::info!(
            chat,
            message = message_id,
            "telegram: message to the assistant"
        );
        tokio::spawn(async move { me.run_chat(&token, chat, message_id, text).await });
    }

    async fn run_chat(self: Arc<Self>, token: &str, chat: i64, message_id: i64, text: String) {
        let lang = self.lang();
        let Some(threads) = self.threads() else {
            return self
                .reply(
                    token,
                    chat,
                    t(lang, "telegram.chat_error"),
                    Some(message_id),
                )
                .await;
        };
        let thread = match self.chat_thread(&threads).await {
            Ok(t) => t,
            Err(e) => {
                tracing::error!("telegram: no chat thread: {e}");
                return self
                    .reply(
                        token,
                        chat,
                        t(lang, "telegram.chat_error"),
                        Some(message_id),
                    )
                    .await;
            }
        };
        // subscribe before posting, so no event of the turn is missed
        let mut live = threads.runner(&thread).subscribe();
        let seq = match threads
            .post(
                &thread,
                PostMessage {
                    text,
                    ..PostMessage::default()
                },
            )
            .await
        {
            Ok(s) => s,
            Err(e) => {
                let key = match &e {
                    ThreadsError::InvalidRequest(_)
                        if threads.settings().default_model().is_none() =>
                    {
                        "telegram.chat_no_model"
                    }
                    _ => "telegram.chat_error",
                };
                tracing::warn!(thread = %thread, "telegram: the message was not posted: {e}");
                return self
                    .reply(token, chat, t(lang, key), Some(message_id))
                    .await;
            }
        };
        let _ = self.api.typing(token, chat).await;
        let mut s = Stream {
            chat,
            reply_to: message_id,
            committed: Vec::new(),
            live: String::new(),
            sent: Vec::new(),
            last: None,
            dirty: false,
        };
        let mut turn: Option<String> = None;
        let mut failure: Option<String> = None;
        loop {
            let wait = if s.dirty {
                tokio::time::Instant::from_std(s.next_at())
            } else {
                tokio::time::Instant::now() + Duration::from_secs(3600)
            };
            let got = tokio::select! {
                r = live.recv() => r,
                _ = tokio::time::sleep_until(wait) => {
                    self.flush(token, &mut s).await;
                    continue;
                }
            };
            let ev = match got {
                Ok(Live::Delta { turn_id, text }) => {
                    if turn.as_deref() == Some(&turn_id) {
                        s.live.push_str(&text);
                        s.dirty = true;
                    }
                    continue;
                }
                Ok(Live::Committed(ev)) => ev,
                Err(RecvError::Lagged(_)) => {
                    // rebuild the committed text from the journal; deltas resume
                    if let Some(tid) = &turn
                        && let Ok(evs) = threads.events_after(&thread, seq).await
                    {
                        s.committed = evs
                            .iter()
                            .filter_map(|e| match &e.kind {
                                EventKind::AssistantMessage { turn_id, text, .. }
                                    if turn_id == tid =>
                                {
                                    Some(text.clone())
                                }
                                _ => None,
                            })
                            .collect();
                        s.live.clear();
                        s.dirty = true;
                    }
                    continue;
                }
                Err(RecvError::Closed) => break,
            };
            let mine = |id: &str| turn.as_deref() == Some(id);
            match ev.kind {
                EventKind::TurnStarted {
                    turn_id, user_seq, ..
                } if user_seq == seq => turn = Some(turn_id),
                // a turn was running: the message joined it and that answer shows it
                EventKind::SteerApplied { user_seq, .. } if user_seq == seq && turn.is_none() => {
                    return;
                }
                EventKind::AssistantMessage { turn_id, text, .. } if mine(&turn_id) => {
                    s.committed.push(text);
                    s.live.clear();
                    s.dirty = true;
                }
                EventKind::ApprovalRequested {
                    turn_id,
                    call_id,
                    tool,
                    args,
                    details,
                    ..
                } if mine(&turn_id) => {
                    // the text so far goes out before the question
                    if s.dirty {
                        self.flush_when_allowed(token, &mut s).await;
                    }
                    let text = approval_text(&tool, &args, details.as_deref(), lang);
                    self.show_approval(token, chat, &thread, &call_id, text)
                        .await;
                }
                EventKind::ApprovalResolved {
                    turn_id,
                    call_id,
                    decision,
                    ..
                } if mine(&turn_id) => self.approval_resolved(token, &call_id, decision).await,
                // «Сделано · Отменить» as its own message with a button (change
                // telegram-ux-p1)
                EventKind::ActionDone {
                    turn_id,
                    summary,
                    undo_id,
                    ..
                } if mine(&turn_id) => {
                    if s.dirty {
                        self.flush_when_allowed(token, &mut s).await;
                    }
                    let kb = undo_id.as_deref().map(|id| undo_keyboard(id, lang));
                    let text = format!("✓ {summary}");
                    if let Err(e) = self
                        .api
                        .send(token, chat, &text, false, None, kb.as_ref())
                        .await
                    {
                        tracing::warn!("telegram: done line not sent: {e}");
                    }
                }
                EventKind::TurnFinished { turn_id, .. } if mine(&turn_id) => break,
                EventKind::TurnFailed { turn_id, class, .. } if mine(&turn_id) => {
                    tracing::warn!(thread = %thread, class = %class, "telegram: the answer failed");
                    failure = Some(failure_text(&class, lang));
                    break;
                }
                EventKind::TurnStopped { turn_id } if mine(&turn_id) => {
                    failure = Some(t(lang, "telegram.chat_stopped").into());
                    break;
                }
                _ => {}
            }
        }
        self.drop_shown(&thread);
        if s.dirty {
            self.flush_when_allowed(token, &mut s).await;
        }
        if let Some(f) = failure {
            self.reply(token, chat, &f, None).await;
        } else if let Some((last, _)) = s.sent.last() {
            // «Ответить голосом» under the answer's last message (change add-telegram-voice)
            self.offer_voice(token, chat, *last, &s.text()).await;
        } else {
            self.reply(
                token,
                chat,
                t(lang, "telegram.chat_empty"),
                Some(message_id),
            )
            .await;
        }
    }

    async fn flush_when_allowed(&self, token: &str, s: &mut Stream) {
        let at = s.next_at();
        if at > Instant::now() {
            tokio::time::sleep_until(tokio::time::Instant::from_std(at)).await;
        }
        self.flush(token, s).await;
    }

    /// Show the answer so far: edit the messages that changed, send the new parts.
    async fn flush(&self, token: &str, s: &mut Stream) {
        s.dirty = false;
        let text = with_diagram_notes(&s.text(), self.lang());
        if text.trim().is_empty() {
            return;
        }
        let mut touched = false;
        for (i, (md, plain)) in answer_chunks(&text).into_iter().enumerate() {
            match s.sent.get(i) {
                Some((_, last)) if *last == md || *last == plain => continue,
                Some((id, _)) => {
                    let id = *id;
                    touched = true;
                    let r = match self.api.edit(token, s.chat, id, &md, true, None).await {
                        Err(e) if e.bad_markup() => self
                            .api
                            .edit(token, s.chat, id, &plain, false, None)
                            .await
                            .map(|_| plain.clone()),
                        r => r.map(|_| md.clone()),
                    };
                    match r {
                        Ok(shown) => s.sent[i].1 = shown,
                        Err(e) => tracing::warn!("telegram: edit failed: {e}"),
                    }
                }
                None => {
                    touched = true;
                    let reply = if i == 0 { Some(s.reply_to) } else { None };
                    let r = match self.api.send(token, s.chat, &md, true, reply, None).await {
                        Err(e) if e.bad_markup() => self
                            .api
                            .send(token, s.chat, &plain, false, reply, None)
                            .await
                            .map(|id| (id, plain.clone())),
                        r => r.map(|id| (id, md.clone())),
                    };
                    match r {
                        Ok(m) => s.sent.push(m),
                        Err(e) => {
                            tracing::warn!("telegram: answer not sent: {e}");
                            break;
                        }
                    }
                }
            }
        }
        if touched {
            s.last = Some(Instant::now());
        }
    }

    async fn show_approval(
        &self,
        token: &str,
        chat: i64,
        thread: &str,
        call_id: &str,
        text: String,
    ) {
        let lang = self.lang();
        let n = self.chat.next.fetch_add(1, Ordering::SeqCst) + 1;
        let kb = approval_keyboard(n, lang);
        match self
            .api
            .send(token, chat, &text, false, None, Some(&kb))
            .await
        {
            Ok(message_id) => {
                self.chat.shown.lock().expect("shown").insert(
                    n,
                    Shown {
                        thread_id: thread.to_string(),
                        call_id: call_id.to_string(),
                        chat,
                        message_id,
                        text,
                    },
                );
            }
            Err(e) => tracing::warn!("telegram: approval request not sent: {e}"),
        }
    }

    /// An approval was resolved (here or in the app): the buttons give way to the decision.
    async fn approval_resolved(&self, token: &str, call_id: &str, d: Decision) {
        let shown = {
            let mut map = self.chat.shown.lock().expect("shown");
            let key = map
                .iter()
                .find(|(_, s)| s.call_id == call_id)
                .map(|(k, _)| *k);
            key.and_then(|k| map.remove(&k))
        };
        if let Some(s) = shown {
            let text = format!("{}\n\n{}", s.text, decision_note(d, self.lang()));
            if let Err(e) = self
                .api
                .edit(token, s.chat, s.message_id, &text, false, None)
                .await
            {
                tracing::warn!("telegram: approval message not updated: {e}");
            }
        }
    }

    fn drop_shown(&self, thread: &str) {
        self.chat
            .shown
            .lock()
            .expect("shown")
            .retain(|_, s| s.thread_id != thread);
    }

    /// A button press. Only the owner's chat may resolve approvals.
    pub(super) async fn callback(self: &Arc<Self>, token: &str, update: i64, q: CallbackQuery) {
        let owner = self.owner().await;
        let chat = q.message.as_ref().map(|m| m.chat.id);
        let from_owner = owner
            .as_ref()
            .is_some_and(|o| chat == Some(o.chat_id) && q.from.id == o.chat_id);
        if !from_owner {
            tracing::info!(
                chat,
                update,
                "telegram: button press from a foreign chat ignored"
            );
            return;
        }
        let lang = self.lang();
        let data = q.data.clone().unwrap_or_default();
        if let Some(id) = data.strip_prefix(CB_QUESTION) {
            return self.answer_captured(token, &q, id).await;
        }
        if let Some(id) = data.strip_prefix(CB_UNDO) {
            return self.undo_pressed(token, &q, id).await;
        }
        if let Some(n) = data.strip_prefix(super::voice::CB_VOICE) {
            return self.voice_pressed(token, &q, n).await;
        }
        let parsed = q.data.as_deref().and_then(parse_callback);
        let target = parsed.and_then(|(n, d)| {
            let map = self.chat.shown.lock().expect("shown");
            map.get(&n)
                .map(|s| (s.thread_id.clone(), s.call_id.clone(), d))
        });
        let (toast, ok) = match (target, self.threads()) {
            (Some((thread, call, d)), Some(threads)) => match threads
                .approve(&thread, &call, d)
                .await
            {
                Ok(()) => {
                    tracing::info!(update, decision = d.as_str(), "telegram: approval resolved");
                    (decision_note(d, lang), true)
                }
                Err(e) => {
                    tracing::info!(update, "telegram: approval not pending: {e}");
                    (t(lang, "telegram.approval_gone"), false)
                }
            },
            _ => (t(lang, "telegram.approval_gone"), false),
        };
        if let Err(e) = self.api.answer_callback(token, &q.id, toast).await {
            tracing::warn!("telegram: answerCallbackQuery failed: {e}");
        }
        // a stale keyboard is removed (a resolved one is updated by the answer's stream)
        if !ok && let Some(m) = &q.message {
            let text = m.text.clone().unwrap_or_default();
            if !text.is_empty() {
                let text = format!("{text}\n\n{}", t(lang, "telegram.approval_gone"));
                let _ = self
                    .api
                    .edit(token, m.chat.id, m.message_id, &text, false, None)
                    .await;
            }
        }
    }

    /// «Это вопрос — ответить»: the capture leaves the Inbox and goes to the assistant.
    async fn answer_captured(self: &Arc<Self>, token: &str, q: &CallbackQuery, item_id: &str) {
        let lang = self.lang();
        let item = self
            .inbox
            .get(item_id)
            .await
            .ok()
            .filter(|i| i.status == "inbox");
        let Some(item) = item else {
            let _ = self
                .api
                .answer_callback(token, &q.id, t(lang, "telegram.approval_gone"))
                .await;
            return;
        };
        if let Err(e) = self.inbox.delete(&item.id).await {
            tracing::warn!("telegram: capture not removed before the answer: {e}");
        }
        let _ = self.api.answer_callback(token, &q.id, "").await;
        if let Some(m) = &q.message {
            let text = m.text.clone().unwrap_or_default();
            let _ = self
                .api
                .edit(token, m.chat.id, m.message_id, &text, false, None)
                .await;
            self.start_chat(token, m.chat.id, m.message_id, item.text);
        }
    }

    /// «Отменить» under a done action.
    async fn undo_pressed(&self, token: &str, q: &CallbackQuery, undo_id: &str) {
        let lang = self.lang();
        let Some(threads) = self.threads() else {
            return;
        };
        match threads.undo(undo_id).await {
            Ok(e) => {
                let _ = self
                    .api
                    .answer_callback(token, &q.id, t(lang, "telegram.undone"))
                    .await;
                if let Some(m) = &q.message {
                    let text = format!("{}: {}", t(lang, "telegram.undone"), e.summary);
                    let _ = self
                        .api
                        .edit(token, m.chat.id, m.message_id, &text, false, None)
                        .await;
                }
            }
            Err(e) => {
                tracing::info!("telegram: undo failed: {e}");
                let text = match &e {
                    ThreadsError::Conflict(code, _) => lh_core::errors::app_text(lang, code),
                    _ => t(lang, "telegram.undo_failed").to_string(),
                };
                let _ = self.api.answer_callback(token, &q.id, &text).await;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn question_prefix() {
        assert_eq!(question("? какая погода"), Some("какая погода"));
        assert_eq!(question("  ？что дальше"), Some("что дальше"));
        assert_eq!(question("?"), Some(""));
        assert_eq!(question("купить хлеб?"), None);
    }

    #[test]
    fn markdown_v2_safe_answers() {
        let (md, open) = md_to_md2("**Итог:** 3 дела. См. `lh inbox` (2 шт.)", false);
        assert_eq!(md, "*Итог:* 3 дела\\. См\\. `lh inbox` \\(2 шт\\.\\)");
        assert!(!open);
        // unclosed entities are escaped
        assert_eq!(md_to_md2("a **b `c", false).0, "a \\*\\*b \\`c");
        // headings become bold
        assert_eq!(md_to_md2("## План на день", false).0, "*План на день*");
        // code blocks: only ` and \ escaped inside
        let (md, open) = md_to_md2("```rust\nlet a = b.c(1);\n```\nok.", false);
        assert_eq!(md, "```rust\nlet a = b.c(1);\n```\nok\\.");
        assert!(!open);
        // a block cut by a split is closed and reopened
        let (a, open) = md_to_md2("```\nx = 1", false);
        assert_eq!(a, "```\nx = 1\n```");
        assert!(open);
        let (b, open) = md_to_md2("y = 2\n```\nend.", true);
        assert_eq!(b, "```\ny = 2\n```\nend\\.");
        assert!(!open);
    }

    /// chat-diagrams "Diagram in a Telegram answer" (unit part).
    #[test]
    fn diagram_note_after_mermaid_blocks() {
        let text = "План:\n```mermaid\ngantt\n    title X\n```\nКод:\n```rust\nfn a() {}\n```";
        assert_eq!(
            with_diagram_notes(text, Lang::Ru),
            "План:\n```mermaid\ngantt\n    title X\n```\n📊 Диаграмма — в приложении\nКод:\n```rust\nfn a() {}\n```"
        );
        // an unfinished block (still streaming) gets no note yet
        let open = "```mermaid\nmindmap";
        assert_eq!(with_diagram_notes(open, Lang::En), open);
        let (md, _) = md_to_md2(
            &with_diagram_notes("```mermaid\nA-->B\n```", Lang::En),
            false,
        );
        assert_eq!(md, "```mermaid\nA-->B\n```\n📊 Diagram — open the app");
    }

    #[test]
    fn long_answer_split() {
        let line = "Строка с точками. И скобками (вот) — и **жирным**.";
        let text = vec![line; 300].join("\n");
        let parts = answer_chunks(&text);
        assert!(parts.len() > 1);
        for (md, _) in &parts {
            assert!(utf16_len(md) <= MESSAGE_LIMIT, "{}", utf16_len(md));
        }
        let back: Vec<&str> = parts.iter().map(|(_, p)| p.as_str()).collect();
        assert_eq!(back.join("\n"), text);
        // a long code block stays a code block in every part
        let code = format!("```\n{}\n```", vec!["let x = 1;"; 1000].join("\n"));
        let parts = answer_chunks(&code);
        assert!(parts.len() > 1);
        for (md, _) in &parts {
            assert!(md.starts_with("```") && md.ends_with("```"), "{md}");
            assert!(utf16_len(md) <= MESSAGE_LIMIT);
        }
        // one huge line
        let parts = answer_chunks(&"ж.".repeat(5000));
        assert!(parts.iter().all(|(m, _)| utf16_len(m) <= MESSAGE_LIMIT));
    }

    #[test]
    fn question_detection_and_buttons() {
        assert!(looks_like_question("что у меня завтра"));
        assert!(looks_like_question("Когда встреча с Иваном"));
        assert!(looks_like_question("купить хлеб?"));
        assert!(!looks_like_question("купить хлеб"));
        let kb = question_keyboard("abc", Lang::Ru);
        assert_eq!(kb["inline_keyboard"][0][0]["text"], "Это вопрос — ответить");
        assert_eq!(kb["inline_keyboard"][0][0]["callback_data"], "q:abc");
        let kb = undo_keyboard(&"0".repeat(36), Lang::Ru);
        let data = kb["inline_keyboard"][0][0]["callback_data"]
            .as_str()
            .unwrap();
        assert!(data.len() <= 64, "Telegram allows 64 bytes");
        assert_eq!(kb["inline_keyboard"][0][0]["text"], "Отменить");
    }

    #[test]
    fn bot_command_menu() {
        let c = super::super::bot_commands(Lang::Ru);
        let names: Vec<&str> = c
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["command"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["chat", "capture", "inbox", "brief", "stop", "help"]);
        assert_eq!(c[2]["description"], "Что во «Входящих»");
    }

    #[test]
    fn approval_buttons() {
        let kb = approval_keyboard(7, Lang::Ru);
        assert_eq!(kb["inline_keyboard"][0][0]["text"], "Разрешить");
        assert_eq!(kb["inline_keyboard"][0][1]["text"], "Отклонить");
        assert_eq!(kb["inline_keyboard"][1][0]["text"], "Разрешать сегодня");
        assert_eq!(kb["inline_keyboard"][1][0]["callback_data"], "ap:7:t");
        assert_eq!(parse_callback("ap:7:a"), Some((7, Decision::Allow)));
        assert_eq!(parse_callback("ap:7:d"), Some((7, Decision::Deny)));
        assert_eq!(parse_callback("ap:7:x"), None);
        assert_eq!(parse_callback("zz"), None);
        let en = approval_keyboard(1, Lang::En);
        assert_eq!(en["inline_keyboard"][0][0]["text"], "Allow");
        let text = approval_text("note_write", &json!({"text": "hi"}), None, Lang::Ru);
        assert!(
            text.starts_with("Разрешить «Записать заметку»?") && text.contains("\"hi\""),
            "{text}"
        );
        assert!(!text.contains("note_write"), "{text}");
        let text = approval_text("reminder_add", &json!({}), None, Lang::En);
        assert!(text.starts_with("Allow «Set a reminder»?"), "{text}");
        let text = approval_text(
            "inbox_add",
            &json!({}),
            Some("Добавить во «Входящие»: x"),
            Lang::Ru,
        );
        assert!(text.contains("Добавить во «Входящие»: x"), "{text}");
    }
}
