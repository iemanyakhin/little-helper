//! In-process daemon for client tests (`lh-client`, `lh-desktop`); feature `testing`.
//!
//! [`EchoModel`] answers offline by script, keyed on the last user message:
//! - `slow…`: streams `partial` and then waits until the turn is stopped;
//! - `write:<text>`: asks for `note_write {"text": <text>}` (risk `write`, needs approval),
//!   then answers `written` after the result;
//! - anything else: streams `echo: <text>` in two deltas;
//! - a request with a response schema (memory extraction): `{"candidates":[]}`.
//!
//! Every event comes 30 ms after the previous one, so a client that follows the thread right
//! after posting sees the deltas.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use futures::StreamExt;
use futures::future::BoxFuture;
use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event, Part, Role, StopReason, ToolCall, Usage};
use lh_proto::Risk;
use serde_json::{Value, json};

use crate::tools::{Registry, Tool, ToolCtx};

/// Scripted offline model (see the module docs).
#[derive(Default)]
pub struct EchoModel;

/// Default model address in tests.
pub const MODEL: &str = "fake/echo";

fn last_user_text(req: &ChatRequest) -> String {
    req.messages
        .iter()
        .rev()
        .find(|m| m.role == Role::User)
        .map(|m| {
            m.parts
                .iter()
                .filter_map(|p| match p {
                    Part::Text(t) => Some(t.as_str()),
                    _ => None,
                })
                .collect::<String>()
        })
        .unwrap_or_default()
}

fn has_tool_result(req: &ChatRequest) -> bool {
    req.messages
        .iter()
        .flat_map(|m| &m.parts)
        .any(|p| matches!(p, Part::ToolResult { .. }))
}

fn usage() -> Event {
    Event::Usage(Usage {
        input_tokens: Some(3),
        output_tokens: Some(2),
    })
}

impl crate::ModelClient for EchoModel {
    fn stream(&self, req: ChatRequest) -> BoxStream<'static, Event> {
        let text = last_user_text(&req);
        if text.starts_with("slow") {
            let head = futures::stream::iter([Event::TextDelta("partial".into())]);
            return head.chain(futures::stream::pending()).boxed();
        }
        let events = if req.response_schema.is_some() {
            // memory extraction after a turn: nothing to remember
            vec![
                Event::TextDelta(r#"{"candidates":[]}"#.into()),
                usage(),
                Event::Done(StopReason::EndTurn),
            ]
        } else if let Some(note) = text.strip_prefix("write:") {
            if has_tool_result(&req) {
                vec![
                    Event::TextDelta("written".into()),
                    usage(),
                    Event::Done(StopReason::EndTurn),
                ]
            } else {
                vec![
                    Event::ToolCall(ToolCall {
                        id: "call-1".into(),
                        name: "note_write".into(),
                        args: json!({ "text": note }),
                    }),
                    usage(),
                    Event::Done(StopReason::ToolUse),
                ]
            }
        } else {
            let answer = format!("echo: {text}");
            let mid = answer
                .char_indices()
                .nth(answer.chars().count() / 2)
                .map_or(0, |(i, _)| i);
            vec![
                Event::TextDelta(answer[..mid].to_string()),
                Event::TextDelta(answer[mid..].to_string()),
                usage(),
                Event::Done(StopReason::EndTurn),
            ]
        };
        // like a real model: the answer starts a moment after the request
        futures::stream::iter(events)
            .then(|e| async move {
                tokio::time::sleep(std::time::Duration::from_millis(30)).await;
                e
            })
            .boxed()
    }

    fn has_provider(&self, provider: &str) -> bool {
        provider == "fake" || lh_models::Registry::presets().get(provider).is_some()
    }
}

/// `note_write {text}` (risk `write`): records the text in [`Notes`].
pub type Notes = Arc<Mutex<Vec<String>>>;

struct NoteWrite(Notes);

impl Tool for NoteWrite {
    fn name(&self) -> &str {
        "note_write"
    }
    fn description(&self) -> &str {
        "Save a note (test tool)"
    }
    fn parameters(&self) -> Value {
        json!({"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]})
    }
    fn risk(&self) -> Risk {
        Risk::Write
    }
    fn prepare(&self, args: &Value) -> Result<Option<String>, String> {
        Ok(Some(format!("+ {}", args["text"].as_str().unwrap_or(""))))
    }
    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        let n = self.0.clone();
        Box::pin(async move {
            n.lock()
                .expect("notes")
                .push(args["text"].as_str().unwrap_or("").into());
            Ok("saved".into())
        })
    }
}

/// A daemon serving on a loopback port until dropped.
pub struct TestDaemon {
    pub addr: SocketAddr,
    pub token: String,
    pub notes: Notes,
    shutdown: Option<tokio::sync::oneshot::Sender<()>>,
}

impl TestDaemon {
    pub fn base(&self) -> String {
        format!("http://{}", self.addr)
    }
}

impl Drop for TestDaemon {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

/// `<home>/data` and `<home>/config`, like `LH_HOME`.
pub fn dirs(home: &Path) -> (PathBuf, PathBuf) {
    (home.join("data"), home.join("config"))
}

/// Start a daemon over `home` with [`EchoModel`] and `note_write` on `addr` (port 0: any).
/// `default_model` is set to [`MODEL`] unless `settings.yaml` exists.
pub async fn spawn(home: &Path, addr: SocketAddr) -> anyhow::Result<TestDaemon> {
    lh_models::init_tls();
    let (data, config) = dirs(home);
    let settings = config.join(crate::settings::FILE_NAME);
    if !settings.exists() {
        std::fs::create_dir_all(&config)?;
        std::fs::write(&settings, format!("default_model: {MODEL}\n"))?;
    }
    let notes = Notes::default();
    let d = crate::Daemon::open(
        crate::Options::new(data, config, Arc::new(EchoModel))
            .with_tools(Registry::builtin().with(Arc::new(NoteWrite(notes.clone())))),
    )?;
    let listener = crate::bind(addr).await?;
    let addr = listener.local_addr()?;
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    tokio::spawn(crate::serve(listener, d.router(), async move {
        let _ = rx.await;
    }));
    Ok(TestDaemon {
        addr,
        token: d.token().to_string(),
        notes,
        shutdown: Some(tx),
    })
}
