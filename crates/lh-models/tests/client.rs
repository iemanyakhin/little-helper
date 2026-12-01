//! Client behavior against the scripted mock server: routing, keys, retries, timeouts,
//! structured output (spec: model-providers).

mod common;

use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use futures::StreamExt;
use lh_models::mock::{MockServer, Reply};
use lh_models::{
    ChatRequest, ErrorKind, Event, KeySource, KeyStatus, ProtocolKind, Registry, StopReason,
};
use lh_platform::secrets::MemoryStore;
use serde_json::json;

async fn collect(c: &lh_models::Client, req: ChatRequest) -> Vec<Event> {
    c.stream(req).collect().await
}

fn sse(proto: ProtocolKind, case: &str) -> Reply {
    Reply::sse_file(&fixture(proto, case))
}

fn last_error(ev: &[Event]) -> &lh_models::ModelError {
    match ev.last() {
        Some(Event::Error(e)) => e,
        other => panic!("expected error, got {other:?}"),
    }
}

#[tokio::test]
async fn plain_text_answer_end_to_end() {
    let p = ProtocolKind::ChatCompletions;
    let m = MockServer::start(vec![sse(p, "text.sse")]).await;
    let c = client(registry(p, &m.url()), store_with_key("p"));
    let ev = collect(&c, text_request("p/m-1")).await;
    assert_eq!(ev.first(), Some(&Event::TextDelta("При".into())));
    assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)));
    let r = &m.requests()[0];
    assert_eq!(r.path, "/chat/completions");
    assert_eq!(
        r.header("authorization"),
        Some(&*format!("Bearer {TEST_KEY}"))
    );
    assert_eq!(r.json()["model"], "m-1");
}

#[tokio::test]
async fn same_protocol_different_vendor() {
    let p = ProtocolKind::AnthropicMessages;
    let m = MockServer::start(vec![sse(p, "text.sse")]).await;
    let mut reg = Registry::presets();
    let kimi = reg.get_mut("kimi").unwrap();
    kimi.protocol = ProtocolKind::AnthropicMessages;
    kimi.base_url = format!("{}/anthropic", m.url());
    let c = client(reg, store_with_key("kimi"));
    let ev = collect(&c, text_request("kimi/kimi-k3")).await;
    assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)), "{ev:?}");
    let r = &m.requests()[0];
    assert_eq!(r.path, "/anthropic/v1/messages");
    assert_eq!(r.header("x-api-key"), Some(TEST_KEY));
    assert_eq!(r.header("anthropic-version"), Some("2023-06-01"));
    assert!(
        r.json()["messages"][0]["content"].is_array(),
        "Messages wire format"
    );
}

#[tokio::test]
async fn model_id_containing_a_slash_is_sent_upstream() {
    let p = ProtocolKind::ChatCompletions;
    let m = MockServer::start(vec![sse(p, "text.sse")]).await;
    let mut reg = Registry::presets();
    reg.get_mut("openrouter").unwrap().base_url = m.url();
    let c = client(reg, store_with_key("openrouter"));
    collect(&c, text_request("openrouter/anthropic/claude-x")).await;
    assert_eq!(m.requests()[0].json()["model"], "anthropic/claude-x");
}

#[tokio::test]
async fn openrouter_attribution_header() {
    let p = ProtocolKind::ChatCompletions;
    let m = MockServer::start(vec![sse(p, "text.sse")]).await;
    let mut reg = Registry::presets();
    reg.get_mut("openrouter").unwrap().base_url = m.url();
    let c = client(reg, store_with_key("openrouter"));
    let ev = collect(&c, text_request("openrouter/openai/gpt-6.2-astra")).await;
    assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)));
    let r = &m.requests()[0];
    assert_eq!(r.header("x-openrouter-title"), Some("Little Helper"));
    assert_eq!(
        r.header("authorization"),
        Some(&*format!("Bearer {TEST_KEY}"))
    );
}

#[tokio::test]
async fn unknown_model_address() {
    let c = client(Registry::presets(), Arc::new(MemoryStore::new()));
    let ev = collect(&c, text_request("nope/model-x")).await;
    let e = last_error(&ev);
    assert_eq!(e.kind, ErrorKind::InvalidRequest);
    assert!(e.message.contains("nope"), "{e}");
}

/// platform-secrets "Keychain dialog unanswered": the key read blocks past the (1 s) timeout, the
/// request fails with class `auth`, names the program and the approval, and is not retried.
#[tokio::test]
async fn keychain_dialog_unanswered() {
    let p = ProtocolKind::ChatCompletions;
    let m = MockServer::start(vec![sse(p, "text.sse")]).await;
    let c = client(
        registry(p, &m.url()),
        unanswered_keychain(store_with_key("p")),
    );
    let started = Instant::now();
    let ev = collect(&c, text_request("p/m-1")).await;
    let e = last_error(&ev);
    assert_eq!(e.kind, ErrorKind::Auth, "{e}");
    assert_keychain_timeout_message(&e.message);
    assert!(
        started.elapsed() < Duration::from_millis(1450),
        "not retried"
    );
    assert!(m.requests().is_empty(), "no request without a key");
}

#[tokio::test]
async fn missing_key() {
    let p = ProtocolKind::OpenaiResponses;
    let m = MockServer::start(vec![sse(p, "text.sse")]).await;
    let mut reg = Registry::presets();
    reg.get_mut("openai").unwrap().base_url = m.url();
    let c = client(reg, Arc::new(MemoryStore::new()));
    let ev = collect(&c, text_request("openai/gpt-6.2-astra")).await;
    let e = last_error(&ev);
    assert_eq!(e.kind, ErrorKind::Auth);
    assert!(e.message.contains("keychain:openai"), "{e}");
    assert!(e.message.contains("lh secret set openai"), "{e}");
    assert!(m.requests().is_empty(), "no network call without a key");
}

#[tokio::test]
async fn env_key_source() {
    let p = ProtocolKind::ChatCompletions;
    let m = MockServer::start(vec![sse(p, "text.sse")]).await;
    let mut reg = registry(p, &m.url());
    reg.get_mut("p").unwrap().key = KeySource::Env("P_KEY".into());
    let store = Arc::new(MemoryStore::new());
    let c = client(reg.clone(), store.clone());
    let e = last_error(&collect(&c, text_request("p/m")).await).clone();
    assert!(
        e.message.contains("env:P_KEY") && e.message.contains("export P_KEY"),
        "{e}"
    );
    let c = client(reg, store).with_env(|k| (k == "P_KEY").then(|| TEST_KEY.to_string()));
    let ev = collect(&c, text_request("p/m")).await;
    assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)));
    assert_eq!(c.key_status(c.registry().get("p").unwrap()), KeyStatus::Ok);
}

#[tokio::test]
async fn key_redaction() {
    let p = ProtocolKind::ChatCompletions;
    let echo = format!(
        r#"{{"error":{{"message":"bad request; headers were: Authorization: Bearer {TEST_KEY}","type":"invalid_request_error"}}}}"#
    );
    let m = MockServer::start(vec![Reply::status(400, &echo)]).await;
    let c = client(registry(p, &m.url()), store_with_key("p"));
    let ev = collect(&c, text_request("p/m")).await;
    let e = last_error(&ev);
    assert_eq!(e.kind, ErrorKind::InvalidRequest);
    assert!(!e.message.contains(TEST_KEY), "{e}");
    assert!(!format!("{e:?}").contains(TEST_KEY));
    assert!(e.message.contains("***"), "{e}");
}

#[tokio::test]
async fn rate_limited_then_success() {
    let p = ProtocolKind::OpenaiResponses;
    let m = MockServer::start(vec![
        Reply::status(
            429,
            r#"{"error":{"message":"slow down","type":"rate_limit_error"}}"#,
        )
        .with_header("retry-after", "1"),
        sse(p, "text.sse"),
    ])
    .await;
    let c = client(registry(p, &m.url()), store_with_key("p"));
    let start = Instant::now();
    let ev = collect(&c, text_request("p/m")).await;
    assert!(!ev.iter().any(|e| matches!(e, Event::Error(_))), "{ev:?}");
    assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)));
    assert_eq!(m.requests().len(), 2);
    assert!(
        start.elapsed() >= Duration::from_millis(950),
        "retry-after respected"
    );
}

#[tokio::test]
async fn retry_after_is_capped() {
    let policy = lh_models::RetryPolicy::default();
    let e = lh_models::ModelError::new(ErrorKind::RateLimit, "x")
        .with_retry_after(Some(Duration::from_secs(600)));
    assert_eq!(policy.delay(0, &e), Duration::from_secs(30));
    let e = lh_models::ModelError::new(ErrorKind::Server, "x");
    let d = policy.delay(2, &e);
    assert!(
        d >= Duration::from_secs(4) && d <= Duration::from_secs(5),
        "{d:?}"
    );
}

#[tokio::test]
async fn server_errors_retried_three_times() {
    let m = MockServer::start(vec![Reply::status(503, "{}")]).await;
    let c = client(
        registry(ProtocolKind::ChatCompletions, &m.url()),
        store_with_key("p"),
    );
    let ev = collect(&c, text_request("p/m")).await;
    assert_eq!(last_error(&ev).kind, ErrorKind::Server);
    assert_eq!(m.requests().len(), 4, "1 attempt + 3 retries");
}

#[tokio::test]
async fn authentication_failure_is_not_retried() {
    let m = MockServer::start(vec![Reply::status(
        401,
        r#"{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}"#,
    )])
    .await;
    let c = client(
        registry(ProtocolKind::AnthropicMessages, &m.url()),
        store_with_key("p"),
    );
    let ev = collect(&c, text_request("p/m")).await;
    assert_eq!(last_error(&ev).kind, ErrorKind::Auth);
    assert_eq!(m.requests().len(), 1);
}

#[tokio::test]
async fn out_of_credits() {
    let p = ProtocolKind::ChatCompletions;
    let m = MockServer::start(vec![Reply::status(
        402,
        &read_fixture(p, "openrouter_402.json"),
    )])
    .await;
    let mut reg = Registry::presets();
    reg.get_mut("openrouter").unwrap().base_url = m.url();
    let c = client(reg, store_with_key("openrouter"));
    let ev = collect(&c, text_request("openrouter/anthropic/claude-x")).await;
    let e = last_error(&ev);
    assert_eq!(e.kind, ErrorKind::Billing, "{e}");
    assert_eq!(m.requests().len(), 1, "billing is not retried");
}

#[tokio::test]
async fn stream_breaks_midway() {
    let p = ProtocolKind::ChatCompletions;
    let chunks = lh_models::mock::split_events(&read_fixture(p, "text.sse"));
    // role chunk + two text deltas, then the connection drops
    let m = MockServer::start(vec![Reply::DropAfter(chunks[..3].to_vec())]).await;
    let c = client(registry(p, &m.url()), store_with_key("p"));
    let ev = collect(&c, text_request("p/m")).await;
    assert_eq!(ev.len(), 3, "{ev:?}");
    assert_eq!(ev[0], Event::TextDelta("При".into()));
    assert_eq!(ev[1], Event::TextDelta("вет".into()));
    assert_eq!(last_error(&ev).kind, ErrorKind::Network);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(m.requests().len(), 1, "no new request after events");
}

#[tokio::test]
async fn silent_server() {
    let m = MockServer::start(vec![Reply::Hang]).await;
    let mut reg = registry(ProtocolKind::OpenaiResponses, &m.url());
    reg.get_mut("p").unwrap().idle_timeout = Duration::from_millis(150);
    let c = client(reg, store_with_key("p")).with_retry(lh_models::RetryPolicy {
        max_retries: 0,
        ..fast_retry()
    });
    let start = Instant::now();
    let ev = collect(&c, text_request("p/m")).await;
    assert_eq!(last_error(&ev).kind, ErrorKind::Timeout);
    assert!(start.elapsed() >= Duration::from_millis(150));
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[tokio::test]
async fn stall_after_first_event_times_out_without_retry() {
    let p = ProtocolKind::ChatCompletions;
    let chunks = lh_models::mock::split_events(&read_fixture(p, "text.sse"));
    let m = MockServer::start(vec![Reply::StallAfter(chunks[..2].to_vec())]).await;
    let mut reg = registry(p, &m.url());
    reg.get_mut("p").unwrap().idle_timeout = Duration::from_millis(150);
    let c = client(reg, store_with_key("p"));
    let ev = collect(&c, text_request("p/m")).await;
    assert_eq!(ev[0], Event::TextDelta("При".into()));
    assert_eq!(last_error(&ev).kind, ErrorKind::Timeout);
    assert_eq!(m.requests().len(), 1);
}

fn structured(model: &str) -> ChatRequest {
    ChatRequest {
        response_schema: Some(kind_schema()),
        ..ChatRequest::user(model, "Какой сегодня тип дня?")
    }
}

#[tokio::test]
async fn valid_structured_answer() {
    for p in ProtocolKind::ALL {
        let m = MockServer::start(vec![sse(p, "structured_valid.sse")]).await;
        let c = client(registry(p, &m.url()), store_with_key("p"));
        let a = c.complete(structured("p/m")).await.unwrap();
        assert_eq!(a.json, Some(json!({"kind": "weekday"})), "{p}");
    }
}

#[tokio::test]
async fn invalid_structured_answer() {
    for p in ProtocolKind::ALL {
        let m = MockServer::start(vec![sse(p, "structured_invalid.sse")]).await;
        let c = client(registry(p, &m.url()), store_with_key("p"));
        let e = c.complete(structured("p/m")).await.unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidOutput, "{p}: {e}");
        assert_eq!(e.raw.as_deref(), Some(r#"{"foo":1}"#), "{p}");
    }
}

#[tokio::test]
async fn invalid_schema_is_rejected_before_network() {
    let m = MockServer::start(vec![Reply::Hang]).await;
    let c = client(
        registry(ProtocolKind::ChatCompletions, &m.url()),
        store_with_key("p"),
    );
    let req = ChatRequest {
        response_schema: Some(json!({"type": 12})),
        ..ChatRequest::user("p/m", "x")
    };
    let e = c.complete(req).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidRequest);
    assert!(m.requests().is_empty());
}

#[tokio::test]
async fn remote_models_lists_catalog_ids() {
    let p = ProtocolKind::ChatCompletions;
    let m = MockServer::start(vec![Reply::status(
        200,
        &read_fixture(p, "openrouter_models.json"),
    )])
    .await;
    let mut reg = Registry::presets();
    reg.get_mut("openrouter").unwrap().base_url = m.url();
    let c = client(reg, Arc::new(MemoryStore::new()));
    let ids = c.remote_models("openrouter").await.unwrap();
    assert!(
        ids.contains(&"anthropic/claude-opus-5-5".to_string()),
        "{ids:?}"
    );
    let r = &m.requests()[0];
    assert_eq!((r.method.as_str(), r.path.as_str()), ("GET", "/models"));
    assert_eq!(r.header("authorization"), None, "no key stored, none sent");
}

#[tokio::test]
async fn exactly_one_content_type_header() {
    for p in [
        ProtocolKind::OpenaiResponses,
        ProtocolKind::AnthropicMessages,
        ProtocolKind::ChatCompletions,
    ] {
        let m = MockServer::start(vec![sse(p, "text.sse")]).await;
        let c = client(registry(p, &m.url()), store_with_key("p"));
        let _ = collect(&c, text_request("p/m-1")).await;
        let r = &m.requests()[0];
        let n = r
            .headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .count();
        assert_eq!(n, 1, "{p:?}: {:?}", r.headers);
        assert_eq!(r.header("content-type"), Some("application/json"));
    }
}
