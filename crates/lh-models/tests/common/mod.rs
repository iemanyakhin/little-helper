#![allow(dead_code)]

use std::path::PathBuf;
use std::sync::Arc;

use lh_models::protocol::{parse_all, protocol};
use lh_models::{
    ChatRequest, Client, Event, Message, Part, ProtocolKind, ProviderConfig, Registry, RetryPolicy,
    ToolCall, ToolSpec,
};
use lh_platform::secrets::{MemoryStore, SecretStore};
use serde_json::json;

pub const TEST_KEY: &str = "sk-test-not-a-real-key-123";

pub fn fixture(proto: ProtocolKind, case: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(proto.as_str())
        .join(case)
}

pub fn read_fixture(proto: ProtocolKind, case: &str) -> String {
    let p = fixture(proto, case);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// Parse an SSE fixture with `proto`'s parser for `req`, feeding it in small uneven chunks.
pub fn parse_fixture(proto: ProtocolKind, case: &str, req: &ChatRequest) -> Vec<Event> {
    parse_text(proto, &read_fixture(proto, case), req)
}

pub fn parse_text(proto: ProtocolKind, text: &str, req: &ChatRequest) -> Vec<Event> {
    let bytes = text.as_bytes();
    let chunks: Vec<&[u8]> = bytes.chunks(37).collect();
    let mut parser = protocol(proto).parser(req);
    parse_all(parser.as_mut(), &chunks)
}

pub fn time_now_tool() -> ToolSpec {
    ToolSpec {
        name: "time_now".into(),
        description: "Current time in a time zone".into(),
        parameters: json!({
            "type": "object",
            "properties": {"tz": {"type": "string"}},
            "required": ["tz"],
        }),
    }
}

pub fn kind_schema() -> serde_json::Value {
    json!({"type": "object", "required": ["kind"], "properties": {"kind": {"type": "string"}}})
}

/// The canonical text request used by golden and replay tests.
pub fn text_request(model: &str) -> ChatRequest {
    ChatRequest {
        system: Some("Ты помощник.".into()),
        ..ChatRequest::user(model, "Скажи привет")
    }
}

/// Follow-up request carrying the assistant tool call and its result.
pub fn round_trip_request(model: &str) -> ChatRequest {
    ChatRequest {
        model: model.into(),
        system: Some("Ты помощник.".into()),
        messages: vec![
            Message::user("Который час в Москве?"),
            Message::assistant(vec![
                Part::Text("Сейчас узнаю.".into()),
                Part::ToolCall(ToolCall {
                    id: "call_1".into(),
                    name: "time_now".into(),
                    args: json!({"tz": "Europe/Moscow"}),
                }),
            ]),
            Message::tool_result("call_1", "2026-12-01T11:40:00+03:00", false),
        ],
        tools: vec![time_now_tool()],
        max_tokens: Some(256),
        temperature: Some(0.2),
        ..ChatRequest::default()
    }
}

/// Registry with one provider `p` of protocol `proto` pointing at `base`.
pub fn registry(proto: ProtocolKind, base: &str) -> Registry {
    let mut r = Registry::empty();
    r.insert(ProviderConfig::new("p", proto, base));
    r
}

pub fn store_with_key(account: &str) -> Arc<dyn SecretStore> {
    let s = MemoryStore::new();
    s.set(account, TEST_KEY).unwrap();
    Arc::new(s)
}

pub fn fast_retry() -> RetryPolicy {
    RetryPolicy {
        max_retries: 3,
        base_delay: std::time::Duration::from_millis(10),
        max_retry_after: std::time::Duration::from_secs(30),
    }
}

pub fn client(reg: Registry, store: Arc<dyn SecretStore>) -> Client {
    Client::new(reg, store)
        .with_env(|_| None)
        .with_retry(fast_retry())
}

/// Events without ids (tool call ids differ per protocol).
pub fn without_ids(events: Vec<Event>) -> Vec<Event> {
    events
        .into_iter()
        .map(|e| match e {
            Event::ToolCall(mut c) => {
                c.id = String::new();
                Event::ToolCall(c)
            }
            e => e,
        })
        .collect()
}

/// A secret store whose calls block for `delay` first, like an unanswered Keychain dialog, then
/// answer from `inner`.
pub struct SlowStore {
    pub inner: Arc<dyn SecretStore>,
    pub delay: std::time::Duration,
}

impl SecretStore for SlowStore {
    fn get(&self, account: &str) -> lh_platform::secrets::Result<Option<String>> {
        std::thread::sleep(self.delay);
        self.inner.get(account)
    }
    fn set(&self, account: &str, value: &str) -> lh_platform::secrets::Result<()> {
        std::thread::sleep(self.delay);
        self.inner.set(account, value)
    }
    fn delete(&self, account: &str) -> lh_platform::secrets::Result<bool> {
        std::thread::sleep(self.delay);
        self.inner.delete(account)
    }
    fn kind(&self) -> &'static str {
        "slow"
    }
}

/// `inner` behind a 1 s secret-store timeout and a 1.5 s delay: every call times out.
pub fn unanswered_keychain(inner: Arc<dyn SecretStore>) -> Arc<dyn SecretStore> {
    Arc::new(lh_platform::secrets::TimeoutStore::new(
        Arc::new(SlowStore {
            inner,
            delay: std::time::Duration::from_millis(1500),
        }),
        std::time::Duration::from_secs(1),
    ))
}

/// The timeout error names the running program and (on macOS) the Keychain approval.
pub fn assert_keychain_timeout_message(message: &str) {
    let exe = std::env::current_exe().unwrap();
    let program = exe.file_name().unwrap().to_string_lossy();
    assert!(message.contains(&format!("`{program}`")), "{message}");
    if cfg!(target_os = "macos") {
        assert!(message.contains("Keychain approval"), "{message}");
    } else {
        assert!(message.contains("approval"), "{message}");
    }
}
