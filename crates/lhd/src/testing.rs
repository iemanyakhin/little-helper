//! In-process daemon for client tests (`lh-client`, `lh-desktop`); feature `testing`.
//!
//! [`EchoModel`] answers offline by script, keyed on the last user message:
//! - `slow…`: streams `partial` and then waits until the turn is stopped;
//! - `write:<text>`: asks for `note_write {"text": <text>}` (risk `write`, needs approval),
//!   then answers `written` after the result;
//! - anything else: streams `echo: <text>` in two deltas;
//! - `diagram:<gantt|mindmap> <project>`: asks for `diagram_data`, then answers with the
//!   `mermaid` source of its result in a ```mermaid block;
//! - anything else: streams `echo: <text>` in two deltas;
//! - a request with a response schema, told apart by the schema's fields:
//!   - Inbox clarification (`parts`): one action per «, »-separated fragment (see
//!     [`clarify_answer`]);
//!   - people capture (`people` + `facts`) and meeting prep (`summary` + `topics`): see
//!     [`people_capture_answer`];
//!   - goal analysis (`refined_title`): an empty proposal;
//!   - anything else (memory extraction): `{"candidates":[]}`, or for a turn `remember:<text>`
//!     one candidate `<text>` replacing the first known fact (if any).
//!
//! [`spawn_e2e`] adds a fake speech recognizer ([`FakeStt`]) and the fake voices, for the
//! end-to-end smoke run (`scripts/e2e-smoke.sh`, example `e2e_daemon`).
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

/// Content of the last tool result in the request.
fn last_tool_result(req: &ChatRequest) -> Option<String> {
    req.messages
        .iter()
        .flat_map(|m| &m.parts)
        .filter_map(|p| match p {
            Part::ToolResult { content, .. } => Some(content.clone()),
            _ => None,
        })
        .next_back()
}

/// Whether the request's response schema has every one of these top-level fields.
fn schema_has(req: &ChatRequest, fields: &[&str]) -> bool {
    req.response_schema
        .as_ref()
        .and_then(|s| s.get("properties"))
        .and_then(Value::as_object)
        .is_some_and(|p| fields.iter().all(|f| p.contains_key(*f)))
}

/// Answer of an Inbox clarification call: the item (between `<<<ITEM` and `ITEM>>>` in the
/// user message) split at «, » into actions. Each part's next action is the fragment with a
/// capital letter; context `@телефон` when it says «позвон», else `@компьютер`; due phrase
/// «завтра» or «сегодня» when the fragment has it; low energy, 15 minutes.
pub fn clarify_answer(input: &str) -> String {
    let item = input
        .split_once("<<<ITEM\n")
        .and_then(|(_, rest)| rest.split_once("\nITEM>>>"))
        .map_or(input, |(t, _)| t)
        .trim();
    let parts: Vec<Value> = item
        .split(", ")
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| {
            let mut next: String = t.chars().take(1).flat_map(char::to_uppercase).collect();
            next.extend(t.chars().skip(1));
            let lower = t.to_lowercase();
            let context = if lower.contains("позвон") {
                "@телефон"
            } else {
                "@компьютер"
            };
            let due = ["завтра", "сегодня"]
                .into_iter()
                .find(|w| lower.contains(w));
            json!({
                "text": t, "kind": "action", "next_action": next, "project": null,
                "context": context, "due_phrase": due, "waiting_on": null, "energy": "low",
                "estimate_min": 15, "reason": null,
            })
        })
        .collect();
    json!({ "parts": parts }).to_string()
}

/// Answer of a people capture call: every run of capitalized words after the first word is a
/// person, written as in the note (so write names in the nominative: «Созвонился: Марина
/// Соколова ищет дизайнера»); the words after the last name are a fact about the first
/// person. Kind `conversation` when the note says «созвон» or «звонил», else `meeting`; `when`
/// is «вчера» or «сегодня» when the note has it.
pub fn people_capture_answer(note: &str) -> String {
    let words: Vec<&str> = note.split_whitespace().collect();
    let is_name = |w: &str| {
        let w = w.trim_matches(|c: char| !c.is_alphanumeric());
        w.chars().next().is_some_and(char::is_uppercase) && w.chars().count() > 1
    };
    let mut people: Vec<String> = Vec::new();
    let mut last_name_end = 0;
    let mut i = 1;
    while i < words.len() {
        if is_name(words[i]) {
            let start = i;
            while i < words.len() && is_name(words[i]) {
                i += 1;
            }
            let name = words[start..i]
                .iter()
                .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
                .collect::<Vec<_>>()
                .join(" ");
            people.push(name);
            last_name_end = i;
        } else {
            i += 1;
        }
    }
    let rest = words[last_name_end.min(words.len())..]
        .join(" ")
        .trim_matches(|c: char| c == ',' || c == '.' || c == ':' || c.is_whitespace())
        .to_string();
    let lower = note.to_lowercase();
    let kind = if lower.contains("созвон") || lower.contains("звонил") {
        "conversation"
    } else {
        "meeting"
    };
    let when = ["вчера", "сегодня"].into_iter().find(|w| lower.contains(w));
    let facts: Vec<Value> = if people.is_empty() || rest.is_empty() {
        vec![]
    } else {
        vec![json!({"person": 0, "text": rest})]
    };
    let people: Vec<Value> = people.iter().map(|n| json!({ "name": n })).collect();
    json!({
        "kind": kind, "when": when, "people": people,
        "note": if rest.is_empty() { note.to_string() } else { rest.clone() },
        "facts": facts,
    })
    .to_string()
}

/// The answer to a request with a response schema (see the module docs).
fn structured_answer(req: &ChatRequest, text: &str) -> String {
    if schema_has(req, &["parts"]) {
        clarify_answer(text)
    } else if schema_has(req, &["people", "facts"]) {
        people_capture_answer(text)
    } else if schema_has(req, &["summary", "topics"]) {
        json!({"summary": "Прошлый разговор: обсуждали план проекта.", "topics": ["план проекта"]})
            .to_string()
    } else if schema_has(req, &["refined_title"]) {
        json!({
            "refined_title": null, "alternatives": [], "deadline_phrase": null,
            "key_results": [], "obstacles": [], "if_then": [], "checks": [],
            "next_action": null, "questions": [],
        })
        .to_string()
    } else {
        extraction_answer(text)
    }
}

/// Answer of a memory extraction call (its input is `lh_memory::extract::input`): a turn whose
/// user message is `remember:<text>` proposes `<text>`, replacing the first known fact listed in
/// the input if there is one; anything else proposes nothing.
fn extraction_answer(input: &str) -> String {
    let Some(text) = input
        .lines()
        .find_map(|l| l.strip_prefix("User: remember:"))
        .map(str::trim)
    else {
        return r#"{"candidates":[]}"#.into();
    };
    let replaces = input
        .lines()
        .skip(1)
        .take_while(|l| !l.is_empty() && !l.starts_with("<<<"))
        .find_map(|l| l.split_once(": ").map(|(id, _)| id.to_string()))
        .filter(|id| id != "(none)");
    json!({"candidates": [{
        "text": text,
        "kind": "fact",
        "entities": [],
        "private": false,
        "replaces_fact_id": replaces,
    }]})
    .to_string()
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
            vec![
                Event::TextDelta(structured_answer(&req, &text)),
                usage(),
                Event::Done(StopReason::EndTurn),
            ]
        } else if let Some(rest) = text.strip_prefix("diagram:") {
            if let Some(result) = last_tool_result(&req).filter(|_| has_tool_result(&req)) {
                // untrusted tool output comes wrapped in <<<DATA …>>> markers
                let body = match (result.find('{'), result.rfind('}')) {
                    (Some(a), Some(b)) if a < b => &result[a..=b],
                    _ => result.as_str(),
                };
                let mermaid = serde_json::from_str::<Value>(body)
                    .ok()
                    .and_then(|v| v["mermaid"].as_str().map(str::to_string))
                    .unwrap_or(result);
                vec![
                    Event::TextDelta(format!("```mermaid\n{mermaid}\n```")),
                    usage(),
                    Event::Done(StopReason::EndTurn),
                ]
            } else {
                let (kind, project) = rest.trim().split_once(' ').unwrap_or((rest.trim(), ""));
                let mut args = json!({ "kind": kind });
                if !project.trim().is_empty() {
                    args["project"] = json!(project.trim());
                }
                vec![
                    Event::ToolCall(ToolCall {
                        id: "call-diagram".into(),
                        name: "diagram_data".into(),
                        args,
                    }),
                    usage(),
                    Event::Done(StopReason::ToolUse),
                ]
            }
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
    spawn_with(home, addr, |o| o).await
}

/// What [`FakeStt`] hears unless told otherwise.
pub const FAKE_STT_TEXT: &str = "Позвонить в автосервис завтра";

/// Size of the fake speech model file [`spawn_e2e`] puts into the cache.
const FAKE_STT_MODEL_BYTES: u64 = 1000;

/// Speech recognizer for tests: hears the same text in every recording, never loads a model.
pub struct FakeStt(pub String);

impl Default for FakeStt {
    fn default() -> Self {
        FakeStt(FAKE_STT_TEXT.into())
    }
}

impl lh_voice::Transcriber for FakeStt {
    fn transcribe(
        &self,
        _model: &Path,
        req: &lh_voice::Request,
    ) -> Result<lh_voice::Transcript, lh_voice::VoiceError> {
        Ok(lh_voice::Transcript {
            text: self.0.clone(),
            language: req.language.code().unwrap_or("ru").into(),
        })
    }
    fn loaded(&self) -> bool {
        false
    }
    fn unload(&self) {}
}

/// [`spawn`] plus a fake speech recognizer ([`FakeStt`] hearing `stt_text`) with its "model"
/// already downloaded into `<home>/cache/stt`: the daemon of the end-to-end smoke run. Nothing
/// leaves the machine: the model is [`EchoModel`], voices are [`crate::speech::FakeEngine`],
/// the model download URL is a closed local port.
pub async fn spawn_e2e(
    home: &Path,
    addr: SocketAddr,
    stt_text: &str,
) -> anyhow::Result<TestDaemon> {
    let stt_dir = home.join("cache").join("stt");
    std::fs::create_dir_all(&stt_dir)?;
    let file = "ggml-small.bin";
    std::fs::write(stt_dir.join(file), vec![0u8; FAKE_STT_MODEL_BYTES as usize])?;
    let engine = Arc::new(FakeStt(stt_text.to_string()));
    spawn_with(home, addr, move |o| {
        let mut o = o.with_stt(engine, Some("http://127.0.0.1:9".into()));
        o.stt_catalog = Some(vec![lh_voice::models::ModelSpec {
            id: "small",
            file,
            bytes: FAKE_STT_MODEL_BYTES,
            sha256: "0000000000000000000000000000000000000000000000000000000000000000",
        }]);
        o
    })
    .await
}

/// [`spawn`] with the options changed by `opts` before the daemon opens.
pub async fn spawn_with(
    home: &Path,
    addr: SocketAddr,
    opts: impl FnOnce(crate::Options) -> crate::Options,
) -> anyhow::Result<TestDaemon> {
    lh_models::init_tls();
    let (data, config) = dirs(home);
    let settings = config.join(crate::settings::FILE_NAME);
    if !settings.exists() {
        std::fs::create_dir_all(&config)?;
        std::fs::write(&settings, format!("default_model: {MODEL}\n"))?;
    }
    let notes = Notes::default();
    let d = crate::Daemon::open(opts(
        crate::Options::new(data, config, Arc::new(EchoModel))
            .with_tools(Registry::builtin().with(Arc::new(NoteWrite(notes.clone()))))
            // never a real voice from a test daemon (change add-tts)
            .with_speech(Arc::new(crate::speech::FakeEngine::new())),
    ))?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clarify_answer_splits_at_commas() {
        let input = "Item:\n<<<ITEM\nкупить батарейки, позвонить в автосервис завтра\nITEM>>>";
        let v: Value = serde_json::from_str(&clarify_answer(input)).unwrap();
        let parts = v["parts"].as_array().unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0]["next_action"], "Купить батарейки");
        assert_eq!(parts[0]["context"], "@компьютер");
        assert_eq!(parts[0]["due_phrase"], Value::Null);
        assert_eq!(parts[1]["context"], "@телефон");
        assert_eq!(parts[1]["due_phrase"], "завтра");
    }

    #[test]
    fn people_capture_answer_takes_capitalized_names() {
        let v: Value = serde_json::from_str(&people_capture_answer(
            "Созвонился вчера: Марина Соколова ищет дизайнера",
        ))
        .unwrap();
        assert_eq!(v["kind"], "conversation");
        assert_eq!(v["when"], "вчера");
        assert_eq!(v["people"], json!([{"name": "Марина Соколова"}]));
        assert_eq!(v["facts"], json!([{"person": 0, "text": "ищет дизайнера"}]));
        let v: Value = serde_json::from_str(&people_capture_answer("встретил кого-то")).unwrap();
        assert_eq!(v["people"], json!([]));
        assert_eq!(v["kind"], "meeting");
    }
}
