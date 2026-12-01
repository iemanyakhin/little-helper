//! `lh chat`, `lh threads`, `lh thread show` through the daemon (specs: cli-chat, daemon-auth).

use std::io::Write;
use std::process::ExitCode;
use std::time::Duration;

use futures::StreamExt;
use lh_proto::{
    ApiError, EventKind, EventList, MessagePosted, PostMessage, Stopped, TEXT_DELTA, TextDelta,
    Thread, ThreadEvent, ThreadList,
};
use serde::de::DeserializeOwned;

/// Exit status when the daemon cannot be reached.
const NOT_RUNNING: u8 = 2;
/// Exit status after Ctrl-C (128 + SIGINT).
const INTERRUPTED: u8 = 130;

/// The API token: `LH_API_TOKEN`, else the `api-token` file in the data directory.
pub fn token_from(env: Option<String>, data_dir: &std::path::Path) -> Option<String> {
    if let Some(t) = env.map(|t| t.trim().to_string()).filter(|t| !t.is_empty()) {
        return Some(t);
    }
    std::fs::read_to_string(data_dir.join(lh_proto::API_TOKEN_FILE))
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

enum Failure {
    NotRunning,
    Api(ApiError),
    Other(String),
}

impl Failure {
    fn report(self, base: &str) -> ExitCode {
        match self {
            Failure::NotRunning => {
                eprintln!("lhd is not running at {base}. Start it with: lhd");
                ExitCode::from(NOT_RUNNING)
            }
            Failure::Api(e) => {
                eprintln!("error [{}]: {}", e.error.code, e.error.message);
                ExitCode::from(1)
            }
            Failure::Other(m) => {
                eprintln!("error: {m}");
                ExitCode::from(1)
            }
        }
    }
}

impl From<reqwest::Error> for Failure {
    fn from(e: reqwest::Error) -> Self {
        if e.is_connect() {
            Failure::NotRunning
        } else {
            Failure::Other(e.to_string())
        }
    }
}

struct Daemon {
    base: String,
    token: Option<String>,
    http: reqwest::Client,
    stream_http: reqwest::Client,
}

impl Daemon {
    fn new(base: &str) -> Daemon {
        let data = lh_platform::paths::current().data;
        Daemon {
            base: base.trim_end_matches('/').to_string(),
            token: token_from(std::env::var(lh_proto::API_TOKEN_ENV).ok(), &data),
            http: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(2))
                .timeout(Duration::from_secs(30))
                .build()
                .expect("http client"),
            // no total timeout: an answer may stream for minutes (keep-alives arrive every 15 s)
            stream_http: reqwest::Client::builder()
                .connect_timeout(Duration::from_secs(2))
                .read_timeout(Duration::from_secs(60))
                .build()
                .expect("http client"),
        }
    }

    fn req(&self, c: &reqwest::Client, m: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        let r = c.request(m, format!("{}{path}", self.base));
        match &self.token {
            Some(t) => r.bearer_auth(t),
            None => r,
        }
    }

    async fn check(r: reqwest::Response) -> Result<reqwest::Response, Failure> {
        if r.status().is_success() {
            return Ok(r);
        }
        let status = r.status();
        let text = r.text().await.unwrap_or_default();
        Err(match serde_json::from_str::<ApiError>(&text) {
            Ok(e) => Failure::Api(e),
            Err(_) => Failure::Other(format!("daemon answered {status}: {text}")),
        })
    }

    async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, Failure> {
        let r = self
            .req(&self.http, reqwest::Method::GET, path)
            .send()
            .await?;
        Ok(Self::check(r).await?.json().await?)
    }

    async fn post<T: DeserializeOwned>(
        &self,
        path: &str,
        body: &impl serde::Serialize,
    ) -> Result<T, Failure> {
        let r = self
            .req(&self.http, reqwest::Method::POST, path)
            .json(body)
            .send()
            .await?;
        Ok(Self::check(r).await?.json().await?)
    }
}

pub async fn chat(
    base: &str,
    thread: Option<String>,
    model: Option<String>,
    text: &str,
) -> ExitCode {
    let d = Daemon::new(base);
    match chat_inner(&d, thread, model, text).await {
        Ok(code) => code,
        Err(f) => f.report(&d.base),
    }
}

async fn chat_inner(
    d: &Daemon,
    thread: Option<String>,
    model: Option<String>,
    text: &str,
) -> Result<ExitCode, Failure> {
    let id = match thread {
        Some(id) => id,
        None => {
            d.post::<Thread>("/v1/threads", &serde_json::json!({}))
                .await?
                .id
        }
    };
    eprintln!("thread: {id}");
    let posted: MessagePosted = d
        .post(
            &format!("/v1/threads/{id}/messages"),
            &PostMessage {
                text: text.to_string(),
                model,
            },
        )
        .await?;
    let r = d
        .req(
            &d.stream_http,
            reqwest::Method::GET,
            &format!("/v1/threads/{id}/stream?after={}", posted.seq),
        )
        .send()
        .await?;
    let mut body = Daemon::check(r).await?.bytes_stream();
    let mut parser = lh_models::sse::SseParser::new();
    let mut follow = Follow::new(posted.seq);
    let ctrl_c = tokio::signal::ctrl_c();
    tokio::pin!(ctrl_c);
    loop {
        let chunk = tokio::select! {
            _ = &mut ctrl_c => {
                follow.end_line();
                let _ = d.post::<Stopped>(&format!("/v1/threads/{id}/stop"), &serde_json::json!({})).await;
                eprintln!("stopped; continue with: lh chat -t {id} <text>");
                return Ok(ExitCode::from(INTERRUPTED));
            }
            c = body.next() => c,
        };
        let chunk = match chunk {
            Some(Ok(c)) => c,
            Some(Err(e)) => return Err(Failure::Other(format!("stream broken: {e}"))),
            None => return Err(Failure::Other("the daemon closed the stream".into())),
        };
        for ev in parser.feed(&chunk) {
            if let Some(code) = follow.on(&ev.event, &ev.data) {
                return Ok(code);
            }
        }
    }
}

/// Follows the stream for the turn that answers `user_seq` and prints it.
struct Follow {
    user_seq: u64,
    turn: Option<String>,
    printed: bool,
    at_line_start: bool,
}

impl Follow {
    fn new(user_seq: u64) -> Follow {
        Follow {
            user_seq,
            turn: None,
            printed: false,
            at_line_start: true,
        }
    }

    fn print(&mut self, t: &str) {
        let mut out = std::io::stdout();
        let _ = out.write_all(t.as_bytes());
        let _ = out.flush();
        if !t.is_empty() {
            self.printed = true;
            self.at_line_start = t.ends_with('\n');
        }
    }

    fn end_line(&mut self) {
        if !self.at_line_start {
            println!();
            self.at_line_start = true;
        }
    }

    fn mine(&self, turn_id: Option<&str>) -> bool {
        self.turn.is_some() && self.turn.as_deref() == turn_id
    }

    /// Handle one SSE event; `Some(status)` when our turn ended.
    fn on(&mut self, name: &str, data: &str) -> Option<ExitCode> {
        if name == TEXT_DELTA {
            if let Ok(d) = serde_json::from_str::<TextDelta>(data)
                && self.mine(Some(&d.turn_id))
            {
                self.print(&d.text);
            }
            return None;
        }
        let e: ThreadEvent = serde_json::from_str(data).ok()?;
        if let EventKind::TurnStarted {
            turn_id, user_seq, ..
        } = &e.kind
            && *user_seq == self.user_seq
        {
            self.turn = Some(turn_id.clone());
            return None;
        }
        if self.turn.is_none() && matches!(e.kind, EventKind::TurnStopped { .. }) {
            // a stop drops queued messages: ours will not be answered
            eprintln!("the thread was stopped before this message was answered");
            return Some(ExitCode::from(1));
        }
        if !self.mine(e.kind.turn_id()) {
            return None;
        }
        match e.kind {
            EventKind::AssistantMessage { text, .. } => {
                if !self.printed {
                    self.print(&text); // deltas were missed (e.g. sent before we subscribed)
                }
                None
            }
            EventKind::TurnFinished { usage, .. } => {
                self.end_line();
                let n = |v: Option<u64>| v.map_or("?".to_string(), |v| v.to_string());
                if usage.input_tokens.is_some() || usage.output_tokens.is_some() {
                    eprintln!(
                        "tokens: in {}, out {}",
                        n(usage.input_tokens),
                        n(usage.output_tokens)
                    );
                }
                Some(ExitCode::SUCCESS)
            }
            EventKind::TurnFailed { class, message, .. } => {
                self.end_line();
                eprintln!("error [{class}]: {message}");
                Some(ExitCode::from(1))
            }
            EventKind::TurnStopped { .. } => {
                self.end_line();
                eprintln!("the turn was stopped");
                Some(ExitCode::from(1))
            }
            _ => None,
        }
    }
}

pub async fn threads(base: &str) -> ExitCode {
    let d = Daemon::new(base);
    match d.get::<ThreadList>("/v1/threads").await {
        Ok(l) if l.threads.is_empty() => {
            println!("no threads yet; start one with: lh chat \"<text>\"");
            ExitCode::SUCCESS
        }
        Ok(l) => {
            for t in l.threads {
                println!(
                    "{}  {:<7}  {}  {}",
                    t.id,
                    t.status.as_str(),
                    t.updated_at,
                    t.title.as_deref().unwrap_or("(untitled)")
                );
            }
            ExitCode::SUCCESS
        }
        Err(f) => f.report(&d.base),
    }
}

/// Readable transcript of a journal.
pub fn transcript(t: &Thread, events: &[ThreadEvent]) -> String {
    let mut out = format!(
        "thread {}: {}\n",
        t.id,
        t.title.as_deref().unwrap_or("(untitled)")
    );
    let mut model = String::new();
    for e in events {
        match &e.kind {
            EventKind::UserMessage { text } => out.push_str(&format!("\nyou: {text}\n")),
            EventKind::TurnStarted { model: m, .. } => model = m.clone(),
            EventKind::AssistantMessage { text, partial, .. } => {
                let mark = if *partial { ", partial" } else { "" };
                out.push_str(&format!("\nassistant ({model}{mark}): {text}\n"));
            }
            EventKind::TurnFinished { .. } => {}
            EventKind::TurnFailed { class, message, .. } => {
                out.push_str(&format!("\n[failed: {class}: {message}]\n"))
            }
            EventKind::TurnStopped { .. } => out.push_str("\n[stopped]\n"),
        }
    }
    out
}

pub async fn show(base: &str, id: &str) -> ExitCode {
    let d = Daemon::new(base);
    let res = async {
        let t: Thread = d.get(&format!("/v1/threads/{id}")).await?;
        let e: EventList = d.get(&format!("/v1/threads/{id}/events")).await?;
        Ok::<_, Failure>(transcript(&t, &e.events))
    }
    .await;
    match res {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(f) => f.report(&d.base),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(seq: u64, kind: EventKind) -> String {
        serde_json::to_string(&ThreadEvent {
            seq,
            ts: String::new(),
            kind,
        })
        .unwrap()
    }

    #[test]
    fn follow_ends_on_own_turn_or_dropped_queue() {
        let mut f = Follow::new(3);
        // another turn's end does not end ours once we know our turn
        let started = |t: &str, u| EventKind::TurnStarted {
            turn_id: t.into(),
            model: "m".into(),
            user_seq: u,
        };
        assert!(f.on("turn_started", &ev(4, started("mine", 3))).is_none());
        let other_end = EventKind::TurnStopped {
            turn_id: "other".into(),
        };
        assert!(f.on("turn_stopped", &ev(5, other_end.clone())).is_none());
        let fin = EventKind::TurnFinished {
            turn_id: "mine".into(),
            stop_reason: "end_turn".into(),
            usage: Default::default(),
        };
        assert!(f.on("turn_finished", &ev(6, fin)).is_some());
        // still queued when the thread is stopped: our message is dropped
        let mut q = Follow::new(3);
        assert!(q.on("turn_stopped", &ev(4, other_end)).is_some());
    }

    #[test]
    fn env_token_overrides_file() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join(lh_proto::API_TOKEN_FILE), "fromfile\n").unwrap();
        assert_eq!(token_from(None, t.path()).as_deref(), Some("fromfile"));
        assert_eq!(
            token_from(Some("fromenv".into()), t.path()).as_deref(),
            Some("fromenv")
        );
        assert_eq!(
            token_from(Some(String::new()), t.path()).as_deref(),
            Some("fromfile")
        );
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(token_from(None, empty.path()), None);
    }
}
