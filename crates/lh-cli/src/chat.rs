//! `lh chat`, `lh threads`, `lh thread show` through the daemon (specs: cli-chat, daemon-auth).

use std::collections::HashSet;
use std::io::{IsTerminal, Write};
use std::process::ExitCode;
use std::time::Duration;

use futures::StreamExt;
use lh_proto::{
    ApiError, ApprovalResolved, Decision, EventKind, EventList, MessagePosted, PostMessage,
    ResolveApproval, Risk, Stopped, TEXT_DELTA, TextDelta, Thread, ThreadEvent, ThreadList,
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
    let interactive = std::io::stdin().is_terminal();
    let ctrl_c = tokio::signal::ctrl_c();
    tokio::pin!(ctrl_c);
    loop {
        let chunk = tokio::select! {
            _ = &mut ctrl_c => return Ok(interrupted(d, &id, &mut follow).await),
            c = body.next() => c,
        };
        let chunk = match chunk {
            Some(Ok(c)) => c,
            Some(Err(e)) => return Err(Failure::Other(format!("stream broken: {e}"))),
            None => return Err(Failure::Other("the daemon closed the stream".into())),
        };
        let mut asks = Vec::new();
        for ev in parser.feed(&chunk) {
            match follow.on(&ev.event, &ev.data) {
                Action::Continue => {}
                Action::Exit(code) => return Ok(code),
                Action::Ask(a) => asks.push(a),
            }
        }
        // skip requests already answered elsewhere (seen later in the same batch)
        asks.retain(|a| !follow.resolved.contains(&a.call_id));
        for a in asks {
            if let Some(d) = &a.details {
                eprintln!("{d}");
            }
            if !interactive {
                eprintln!(
                    "approval needed: {} ({}) {}\n  run: lh approve {id} {} allow|deny|allow-thread",
                    a.tool,
                    a.risk.as_str(),
                    compact(&a.args),
                    a.call_id
                );
                continue;
            }
            let decision = tokio::select! {
                _ = &mut ctrl_c => return Ok(interrupted(d, &id, &mut follow).await),
                dec = ask_terminal(&a) => dec,
            };
            let path = format!("/v1/threads/{id}/approvals/{}", a.call_id);
            match d
                .post::<ApprovalResolved>(&path, &ResolveApproval { decision })
                .await
            {
                Ok(_) => {}
                Err(Failure::Api(e)) if e.error.code == "not_found" => {
                    eprintln!("this approval was already resolved or the turn ended")
                }
                Err(f) => return Err(f),
            }
        }
    }
}

async fn interrupted(d: &Daemon, id: &str, follow: &mut Follow) -> ExitCode {
    follow.end_line();
    let _ = d
        .post::<Stopped>(&format!("/v1/threads/{id}/stop"), &serde_json::json!({}))
        .await;
    eprintln!("stopped; continue with: lh chat -t {id} <text>");
    ExitCode::from(INTERRUPTED)
}

/// Ask on the terminal: allow / deny / allow for this thread. Reads stdin on its own OS
/// thread so Ctrl-C can still stop the turn.
async fn ask_terminal(a: &Ask) -> Decision {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let prompt = format!(
        "\napprove {} ({}) {}?\n[a]llow / [d]eny / allow for this [t]hread: ",
        a.tool,
        a.risk.as_str(),
        compact(&a.args)
    );
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        loop {
            eprint!("{prompt}");
            let _ = std::io::stderr().flush();
            let mut line = String::new();
            match stdin.read_line(&mut line) {
                Ok(0) | Err(_) => {
                    let _ = tx.send(Decision::Deny);
                    return;
                }
                Ok(_) => {}
            }
            let d = match line.trim().to_lowercase().as_str() {
                "a" | "allow" | "y" | "yes" => Decision::Allow,
                "d" | "deny" | "n" | "no" => Decision::Deny,
                "t" | "thread" | "allow-thread" | "allow_thread" => Decision::AllowThread,
                _ => continue,
            };
            let _ = tx.send(d);
            return;
        }
    });
    rx.await.unwrap_or(Decision::Deny)
}

/// JSON arguments on one line, cut to 200 characters.
fn compact(v: &serde_json::Value) -> String {
    let s = v.to_string();
    if s.chars().count() > 200 {
        let cut: String = s.chars().take(200).collect();
        format!("{cut}…")
    } else {
        s
    }
}

/// An approval to ask the user for.
struct Ask {
    call_id: String,
    tool: String,
    risk: Risk,
    args: serde_json::Value,
    details: Option<String>,
}

enum Action {
    Continue,
    Exit(ExitCode),
    Ask(Ask),
}

/// Follows the stream for the turn that answers `user_seq` (or into which it was steered) and
/// prints it: answer text on stdout, tool activity on stderr.
struct Follow {
    user_seq: u64,
    turn: Option<String>,
    printed: bool,
    at_line_start: bool,
    /// Text printed since the last committed assistant message (to detect missed deltas).
    step_printed: bool,
    resolved: HashSet<String>,
}

impl Follow {
    fn new(user_seq: u64) -> Follow {
        Follow {
            user_seq,
            turn: None,
            printed: false,
            at_line_start: true,
            step_printed: false,
            resolved: HashSet::new(),
        }
    }

    fn print(&mut self, t: &str) {
        let mut out = std::io::stdout();
        let _ = out.write_all(t.as_bytes());
        let _ = out.flush();
        if !t.is_empty() {
            self.printed = true;
            self.step_printed = true;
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

    /// Handle one SSE event.
    fn on(&mut self, name: &str, data: &str) -> Action {
        if name == TEXT_DELTA {
            if let Ok(d) = serde_json::from_str::<TextDelta>(data)
                && self.mine(Some(&d.turn_id))
            {
                self.print(&d.text);
            }
            return Action::Continue;
        }
        let Ok(e) = serde_json::from_str::<ThreadEvent>(data) else {
            return Action::Continue;
        };
        match &e.kind {
            EventKind::TurnStarted {
                turn_id, user_seq, ..
            }
            | EventKind::SteerApplied { turn_id, user_seq }
                if *user_seq == self.user_seq =>
            {
                self.turn = Some(turn_id.clone());
                return Action::Continue;
            }
            _ => {}
        }
        if self.turn.is_none() && matches!(e.kind, EventKind::TurnStopped { .. }) {
            // a stop drops queued messages: ours will not be answered
            eprintln!("the thread was stopped before this message was answered");
            return Action::Exit(ExitCode::from(1));
        }
        if !self.mine(e.kind.turn_id()) {
            return Action::Continue;
        }
        match e.kind {
            EventKind::AssistantMessage { text, .. } => {
                if !self.step_printed {
                    self.print(&text); // deltas were missed (e.g. sent before we subscribed)
                }
                self.step_printed = false;
                Action::Continue
            }
            EventKind::ToolCall { tool, args, .. } => {
                self.end_line();
                eprintln!("tool {tool} {}", compact(&args));
                Action::Continue
            }
            EventKind::ToolResult {
                tool,
                content,
                is_error,
                duration_ms,
                ..
            } => {
                if is_error {
                    let first: String = content
                        .lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take(200)
                        .collect();
                    eprintln!("tool {tool} error ({duration_ms} ms): {first}");
                } else {
                    eprintln!("tool {tool} ok ({duration_ms} ms)");
                }
                Action::Continue
            }
            EventKind::ApprovalRequested {
                call_id,
                tool,
                args,
                risk,
                details,
                ..
            } => {
                self.end_line();
                Action::Ask(Ask {
                    call_id,
                    tool,
                    risk,
                    args,
                    details,
                })
            }
            EventKind::ApprovalResolved {
                call_id,
                tool,
                decision,
                ..
            } => {
                eprintln!("approval for {tool}: {}", decision.as_str());
                self.resolved.insert(call_id);
                Action::Continue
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
                Action::Exit(ExitCode::SUCCESS)
            }
            EventKind::TurnFailed { class, message, .. } => {
                self.end_line();
                eprintln!("error [{class}]: {message}");
                Action::Exit(ExitCode::from(1))
            }
            EventKind::TurnStopped { .. } => {
                self.end_line();
                eprintln!("the turn was stopped");
                Action::Exit(ExitCode::from(1))
            }
            _ => Action::Continue,
        }
    }
}

/// `lh approve <thread> <call_id> allow|deny|allow-thread`.
pub async fn approve(base: &str, thread: &str, call_id: &str, decision: Decision) -> ExitCode {
    let d = Daemon::new(base);
    let path = format!("/v1/threads/{thread}/approvals/{call_id}");
    match d
        .post::<ApprovalResolved>(&path, &ResolveApproval { decision })
        .await
    {
        Ok(r) => {
            println!("{}: {}", r.call_id, r.decision.as_str());
            ExitCode::SUCCESS
        }
        Err(f) => f.report(&d.base),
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
            EventKind::ToolCall { tool, args, .. } => {
                out.push_str(&format!("\n[tool {tool} {}]\n", compact(args)))
            }
            EventKind::ToolResult {
                tool,
                content,
                is_error,
                original_bytes,
                ..
            } => {
                let status = if *is_error { "error" } else { "ok" };
                let first: String = content.chars().take(200).collect();
                let more = if content.chars().count() > 200 || original_bytes.is_some() {
                    "…"
                } else {
                    ""
                };
                out.push_str(&format!("[{tool} {status}: {first}{more}]\n"));
            }
            EventKind::ApprovalRequested {
                tool,
                risk,
                details,
                ..
            } => {
                out.push_str(&format!(
                    "[approval requested: {tool} ({})]\n",
                    risk.as_str()
                ));
                if let Some(d) = details {
                    out.push_str(d);
                    if !d.ends_with('\n') {
                        out.push('\n');
                    }
                }
            }
            EventKind::ApprovalResolved { tool, decision, .. } => {
                out.push_str(&format!("[approval {tool}: {}]\n", decision.as_str()))
            }
            EventKind::SteerApplied { .. } => out.push_str("[delivered into the running turn]\n"),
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
        let exits = |a: Action| matches!(a, Action::Exit(_));
        assert!(!exits(f.on("turn_started", &ev(4, started("mine", 3)))));
        let other_end = EventKind::TurnStopped {
            turn_id: "other".into(),
        };
        assert!(!exits(f.on("turn_stopped", &ev(5, other_end.clone()))));
        let fin = |t: &str| EventKind::TurnFinished {
            turn_id: t.into(),
            stop_reason: "end_turn".into(),
            usage: Default::default(),
        };
        assert!(exits(f.on("turn_finished", &ev(6, fin("mine")))));
        // still queued when the thread is stopped: our message is dropped
        let mut q = Follow::new(3);
        assert!(exits(q.on("turn_stopped", &ev(4, other_end))));
        // steered into a running turn: that turn is ours
        let mut s = Follow::new(5);
        assert!(!exits(s.on("turn_started", &ev(2, started("running", 1)))));
        let steer = EventKind::SteerApplied {
            turn_id: "running".into(),
            user_seq: 5,
        };
        assert!(!exits(s.on("steer_applied", &ev(7, steer))));
        assert!(exits(s.on("turn_finished", &ev(9, fin("running")))));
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
