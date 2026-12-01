//! add-model-reasoning-control (spec: model-providers, "Reasoning control" and "Reasoning
//! defaults per model"): the reasoning level on the wire, checked on the bodies the mock server
//! receives.

mod common;

use std::path::Path;
use std::sync::Arc;

use common::*;
use futures::StreamExt;
use lh_models::mock::{MockServer, Reply};
use lh_models::{ChatRequest, Event, ProtocolKind, Reasoning, Registry, StopReason};
use lh_platform::secrets::MemoryStore;
use serde_json::{Value, json};

fn sse(proto: ProtocolKind) -> Reply {
    Reply::sse_file(&fixture(proto, "text.sse"))
}

fn with_reasoning(model: &str, r: Option<Reasoning>) -> ChatRequest {
    ChatRequest {
        reasoning: r,
        ..text_request(model)
    }
}

/// Send `reqs` one after another to provider `p` (protocol `proto`) and return the bodies.
async fn bodies(proto: ProtocolKind, reqs: Vec<ChatRequest>) -> Vec<Value> {
    let m = MockServer::start(reqs.iter().map(|_| sse(proto)).collect()).await;
    let c = client(registry(proto, &m.url()), store_with_key("p"));
    for r in reqs {
        let ev: Vec<Event> = c.stream(r).collect().await;
        assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)), "{ev:?}");
    }
    m.requests().iter().map(|r| r.json()).collect()
}

/// The `ollama` preset with its base URL on the mock server and an optional `providers.yaml`.
async fn ollama_bodies(yaml: &str, reqs: Vec<ChatRequest>) -> Vec<Value> {
    let p = ProtocolKind::ChatCompletions;
    let m = MockServer::start(reqs.iter().map(|_| sse(p)).collect()).await;
    let mut reg = Registry::presets()
        .merge_yaml(yaml, Path::new("/cfg/providers.yaml"))
        .unwrap();
    reg.get_mut("ollama").unwrap().base_url = format!("{}/v1", m.url());
    // the preset has no key (`none`): an empty store is enough
    let c = client(reg, Arc::new(MemoryStore::new()));
    for r in reqs {
        let ev: Vec<Event> = c.stream(r).collect().await;
        assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)), "{ev:?}");
    }
    let rs = m.requests();
    assert!(rs.iter().all(|r| r.path == "/v1/chat/completions"));
    rs.iter().map(|r| r.json()).collect()
}

#[tokio::test]
async fn reasoning_off_on_the_ollama_preset() {
    let b = ollama_bodies(
        "",
        vec![with_reasoning("ollama/qwen3:8b", Some(Reasoning::Off))],
    )
    .await;
    assert_eq!(b[0]["model"], "qwen3:8b");
    assert_eq!(b[0]["reasoning_effort"], "none", "{}", b[0]);
    assert!(b[0].get("think").is_none());
}

#[tokio::test]
async fn reasoning_level_on_responses() {
    let b = bodies(
        ProtocolKind::OpenaiResponses,
        vec![with_reasoning("p/m", Some(Reasoning::Low))],
    )
    .await;
    assert_eq!(b[0]["reasoning"], json!({"effort": "low"}), "{}", b[0]);
    assert!(b[0].get("reasoning_effort").is_none());
}

#[tokio::test]
async fn reasoning_off_on_responses() {
    let b = bodies(
        ProtocolKind::OpenaiResponses,
        vec![with_reasoning("p/m", Some(Reasoning::Off))],
    )
    .await;
    assert_eq!(b[0]["reasoning"], json!({"effort": "none"}), "{}", b[0]);
}

#[tokio::test]
async fn no_reasoning_setting() {
    for proto in ProtocolKind::ALL {
        let b = bodies(proto, vec![with_reasoning("p/m", None)]).await;
        assert!(b[0].get("reasoning").is_none(), "{proto}: {}", b[0]);
        assert!(b[0].get("reasoning_effort").is_none(), "{proto}: {}", b[0]);
    }
    // the ollama preset adds nothing on its own either
    let b = ollama_bodies("", vec![with_reasoning("ollama/qwen3:8b", None)]).await;
    assert!(b[0].get("reasoning_effort").is_none(), "{}", b[0]);
}

#[tokio::test]
async fn protocol_without_reasoning_control() {
    let b = bodies(
        ProtocolKind::AnthropicMessages,
        vec![with_reasoning("p/m", Some(Reasoning::Off))],
    )
    .await;
    for f in ["reasoning", "reasoning_effort", "thinking"] {
        assert!(b[0].get(f).is_none(), "{f}: {}", b[0]);
    }
}

#[tokio::test]
async fn per_model_default_from_configuration() {
    let yaml = "ollama:\n  reasoning: {\"qwen3:8b\": off, \"*\": low}\n";
    let b = ollama_bodies(
        yaml,
        vec![
            with_reasoning("ollama/qwen3:8b", None),
            with_reasoning("ollama/llama3", None),
            with_reasoning("ollama/qwen3:8b", Some(Reasoning::High)),
        ],
    )
    .await;
    assert_eq!(b[0]["reasoning_effort"], "none");
    assert_eq!(b[1]["reasoning_effort"], "low");
    assert_eq!(b[2]["reasoning_effort"], "high");
}

#[test]
fn invalid_reasoning_level_in_configuration() {
    let e = Registry::presets()
        .merge_yaml(
            "ollama:\n  reasoning: {\"*\": maybe}\n",
            Path::new("/cfg/providers.yaml"),
        )
        .unwrap_err()
        .to_string();
    assert!(e.contains("ollama") && e.contains("maybe"), "{e}");
}

#[test]
fn extra_overrides_reasoning() {
    let req = ChatRequest {
        reasoning: Some(Reasoning::Off),
        extra: serde_json::from_value(json!({"reasoning_effort": "minimal"})).unwrap(),
        ..text_request("p/m")
    };
    let cfg = lh_models::ProviderConfig::new("p", ProtocolKind::ChatCompletions, "http://x");
    let body = lh_models::protocol::protocol(ProtocolKind::ChatCompletions)
        .build(&req, "m", &cfg)
        .body;
    assert_eq!(body["reasoning_effort"], "minimal");
}

/// A 400 such as OpenAI's for a model without reasoning control.
fn reasoning_rejected(field: &str) -> Reply {
    Reply::status(
        400,
        &json!({"error": {
            "message": format!("Unsupported parameter: '{field}' is not supported with this model."),
            "type": "invalid_request_error",
            "param": field,
            "code": "unsupported_parameter"
        }})
        .to_string(),
    )
}

#[tokio::test]
async fn rejected_reasoning_is_retried_without_the_field() {
    for (proto, field) in [
        (ProtocolKind::ChatCompletions, "reasoning_effort"),
        (ProtocolKind::OpenaiResponses, "reasoning"),
    ] {
        let m = MockServer::start(vec![reasoning_rejected(field), sse(proto), sse(proto)]).await;
        let c = client(registry(proto, &m.url()), store_with_key("p"));
        for _ in 0..2 {
            let ev: Vec<Event> = c
                .stream(with_reasoning("p/m", Some(Reasoning::Off)))
                .collect()
                .await;
            assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)), "{ev:?}");
        }
        let b: Vec<Value> = m.requests().iter().map(|r| r.json()).collect();
        assert_eq!(b.len(), 3, "{proto}: one retry, then no new rejection");
        assert!(b[0].get(field).is_some(), "{proto}: {}", b[0]);
        // the retry and every later request to this provider and model omit the field
        assert!(b[1].get(field).is_none(), "{proto}: {}", b[1]);
        assert!(b[2].get(field).is_none(), "{proto}: {}", b[2]);
    }
}

#[tokio::test]
async fn rejected_reasoning_is_remembered_per_model() {
    let p = ProtocolKind::ChatCompletions;
    let m = MockServer::start(vec![reasoning_rejected("reasoning_effort"), sse(p), sse(p)]).await;
    let c = client(registry(p, &m.url()), store_with_key("p"));
    for model in ["p/old", "p/new"] {
        let ev: Vec<Event> = c
            .stream(with_reasoning(model, Some(Reasoning::Off)))
            .collect()
            .await;
        assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)), "{ev:?}");
    }
    let b: Vec<Value> = m.requests().iter().map(|r| r.json()).collect();
    assert_eq!(b[1]["model"], "old");
    assert!(b[1].get("reasoning_effort").is_none());
    // another model of the same provider still gets the field
    assert_eq!(b[2]["model"], "new");
    assert_eq!(b[2]["reasoning_effort"], "none", "{}", b[2]);
}

#[tokio::test]
async fn other_bad_request_is_not_retried_without_reasoning() {
    let p = ProtocolKind::ChatCompletions;
    let bad = json!({"error": {"message": "messages: must not be empty", "type": "invalid_request_error"}});
    let m = MockServer::start(vec![Reply::status(400, &bad.to_string()), sse(p)]).await;
    let c = client(registry(p, &m.url()), store_with_key("p"));
    let ev: Vec<Event> = c
        .stream(with_reasoning("p/m", Some(Reasoning::Off)))
        .collect()
        .await;
    assert!(
        matches!(ev.last(), Some(Event::Error(e)) if e.kind == lh_models::ErrorKind::InvalidRequest),
        "{ev:?}"
    );
    assert_eq!(m.requests().len(), 1);
}

#[tokio::test]
async fn reasoning_rejection_without_a_reasoning_field_is_not_retried() {
    // nothing to drop: the request carried no reasoning setting
    let p = ProtocolKind::ChatCompletions;
    let m = MockServer::start(vec![reasoning_rejected("reasoning_effort"), sse(p)]).await;
    let c = client(registry(p, &m.url()), store_with_key("p"));
    let ev: Vec<Event> = c.stream(with_reasoning("p/m", None)).collect().await;
    assert!(matches!(ev.last(), Some(Event::Error(_))), "{ev:?}");
    assert_eq!(m.requests().len(), 1);
}
