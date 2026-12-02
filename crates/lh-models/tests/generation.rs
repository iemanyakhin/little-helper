//! add-generation-limits (spec: model-providers, "Generation options", "Generation defaults per
//! model", "Request deadline", "Degenerate output guard", "Rejected sampling parameters"):
//! bodies the mock server receives, and streams cut by time or by a looping model.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::*;
use futures::StreamExt;
use lh_models::mock::{MockServer, Reply};
use lh_models::{ChatRequest, ErrorKind, Event, ProtocolKind, Registry, StopReason};
use lh_platform::secrets::MemoryStore;
use serde_json::{Value, json};

fn sse(proto: ProtocolKind) -> Reply {
    Reply::sse_file(&fixture(proto, "text.sse"))
}

fn limited(model: &str) -> ChatRequest {
    ChatRequest {
        max_tokens: Some(300),
        temperature: Some(0.0),
        top_p: Some(0.9),
        stop: vec!["</answer>".into()],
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

/// A registry from presets plus `yaml`, with `ollama` pointed at `base`.
fn ollama_registry(yaml: &str, base: &str) -> Registry {
    let mut reg = Registry::presets()
        .merge_yaml(yaml, Path::new("/cfg/providers.yaml"))
        .unwrap();
    reg.get_mut("ollama").unwrap().base_url = format!("{base}/v1");
    reg
}

#[tokio::test]
async fn generation_options_on_chat_completions() {
    let b = bodies(ProtocolKind::ChatCompletions, vec![limited("p/m")]).await;
    assert_eq!(b[0]["max_tokens"], 300, "{}", b[0]);
    assert_eq!(b[0]["temperature"], 0.0);
    assert_eq!(b[0]["top_p"], 0.9);
    assert_eq!(b[0]["stop"], json!(["</answer>"]));
}

#[tokio::test]
async fn generation_options_on_responses() {
    let b = bodies(ProtocolKind::OpenaiResponses, vec![limited("p/m")]).await;
    assert_eq!(b[0]["max_output_tokens"], 300, "{}", b[0]);
    assert_eq!(b[0]["temperature"], 0.0);
    assert_eq!(b[0]["top_p"], 0.9);
    assert!(b[0].get("max_tokens").is_none());
    // the Responses API has no stop sequences
    assert!(b[0].get("stop").is_none());
}

#[tokio::test]
async fn generation_options_on_anthropic_messages() {
    let b = bodies(ProtocolKind::AnthropicMessages, vec![limited("p/m")]).await;
    assert_eq!(b[0]["max_tokens"], 300, "{}", b[0]);
    assert_eq!(b[0]["temperature"], 0.0);
    assert_eq!(b[0]["top_p"], 0.9);
    assert_eq!(b[0]["stop_sequences"], json!(["</answer>"]));
}

#[tokio::test]
async fn no_generation_options() {
    for proto in ProtocolKind::ALL {
        let b = bodies(proto, vec![text_request("p/m")]).await;
        for f in [
            "temperature",
            "top_p",
            "stop",
            "stop_sequences",
            "max_output_tokens",
        ] {
            assert!(b[0].get(f).is_none(), "{proto} {f}: {}", b[0]);
        }
        if proto != ProtocolKind::AnthropicMessages {
            // Anthropic requires max_tokens and keeps its default
            assert!(b[0].get("max_tokens").is_none(), "{proto}: {}", b[0]);
        }
    }
}

#[tokio::test]
async fn generation_defaults_from_configuration() {
    let p = ProtocolKind::ChatCompletions;
    let m = MockServer::start(vec![sse(p)]).await;
    let yaml = "ollama:\n  generation:\n    \"*\": {temperature: 0, max_tokens: 512, deadline_s: 60, idle_timeout_s: 15}\n    \"qwen3:8b\": {max_tokens: 1024, top_p: 0.8}\n";
    let c = client(
        ollama_registry(yaml, &m.url()),
        Arc::new(MemoryStore::new()),
    );
    let reqs = [
        text_request("ollama/llama3"),
        text_request("ollama/qwen3:8b"),
        ChatRequest {
            temperature: Some(0.7),
            max_tokens: Some(64),
            ..text_request("ollama/qwen3:8b")
        },
    ];
    for r in reqs {
        let ev: Vec<Event> = c.stream(r).collect().await;
        assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)), "{ev:?}");
    }
    let b: Vec<Value> = m.requests().iter().map(|r| r.json()).collect();
    // `*` for any model
    assert_eq!(b[0]["temperature"], 0.0, "{}", b[0]);
    assert_eq!(b[0]["max_tokens"], 512);
    assert!(b[0].get("top_p").is_none());
    // the model's entry over `*`, field by field
    assert_eq!(b[1]["max_tokens"], 1024, "{}", b[1]);
    assert_eq!(b[1]["top_p"], 0.8);
    assert_eq!(b[1]["temperature"], 0.0);
    // the request's own values win
    assert_eq!(b[2]["max_tokens"], 64, "{}", b[2]);
    assert_eq!(b[2]["temperature"], 0.7);
    assert_eq!(b[2]["top_p"], 0.8);

    let reg = ollama_registry(yaml, &m.url());
    let g = reg.get("ollama").unwrap().generation_for("qwen3:8b");
    assert_eq!(g.deadline_s, Some(60.0));
    assert_eq!(g.idle_timeout_s, Some(15.0));
}

#[test]
fn ollama_preset_bounds_every_call() {
    let reg = Registry::presets();
    let g = reg.get("ollama").unwrap().generation_for("qwen3.5:4b");
    assert_eq!(g.max_tokens, Some(4096));
    assert_eq!(g.deadline_s, Some(300.0));
    assert_eq!(g.idle_timeout_s, Some(30.0));
    assert_eq!(g.temperature, None, "chat keeps the model's sampling");
    // other presets set nothing
    for id in ["openai", "anthropic", "kimi", "openrouter", "chatgpt"] {
        assert_eq!(
            reg.get(id).unwrap().generation_for("m"),
            Default::default(),
            "{id}"
        );
    }
    // a user's `*` entry overrides the preset field by field
    let reg = Registry::presets()
        .merge_yaml(
            "ollama:\n  generation: {\"*\": {deadline_s: 60}}\n",
            Path::new("/cfg/providers.yaml"),
        )
        .unwrap();
    let g = reg.get("ollama").unwrap().generation_for("x");
    assert_eq!(g.deadline_s, Some(60.0));
    assert_eq!(g.max_tokens, Some(4096));
}

#[test]
fn invalid_generation_default() {
    for (yaml, word) in [
        (
            "ollama:\n  generation: {\"*\": {deadline_s: 0}}\n",
            "deadline_s",
        ),
        (
            "ollama:\n  generation: {\"*\": {max_tokens: 0}}\n",
            "max_tokens",
        ),
        ("ollama:\n  generation: {\"*\": {colour: red}}\n", "colour"),
    ] {
        let e = Registry::presets()
            .merge_yaml(yaml, Path::new("/cfg/providers.yaml"))
            .unwrap_err()
            .to_string();
        assert!(e.contains("ollama") && e.contains(word), "{e}");
    }
}

/// One chat-completions chunk with `content`.
fn chunk(content: &str) -> String {
    format!(
        "data: {}\n\n",
        json!({"id": "x", "object": "chat.completion.chunk", "choices": [{"index": 0, "delta": {"content": content}, "finish_reason": null}]})
    )
}

#[tokio::test]
async fn slow_stream_past_the_deadline() {
    let p = ProtocolKind::ChatCompletions;
    // a model that keeps talking: every chunk well inside the idle limit
    let m = MockServer::start(vec![Reply::Trickle {
        head: vec![chunk("Думаю")],
        repeat: chunk(" и думаю"),
        gap: Duration::from_millis(40),
    }])
    .await;
    let c = client(registry(p, &m.url()), store_with_key("p"));
    let req = ChatRequest {
        deadline: Some(Duration::from_millis(400)),
        ..text_request("p/m")
    };
    let started = Instant::now();
    let ev: Vec<Event> = c.stream(req).collect().await;
    let took = started.elapsed();
    assert!(took < Duration::from_secs(3), "{took:?}");
    assert!(matches!(ev.first(), Some(Event::TextDelta(_))), "{ev:?}");
    match ev.last() {
        Some(Event::Error(e)) => {
            assert_eq!(e.kind, ErrorKind::Timeout, "{e}");
            assert!(e.message.contains("deadline"), "{e}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(ev.iter().filter(|e| e.is_terminal()).count(), 1);
    assert_eq!(m.requests().len(), 1, "a deadline is not retried");
}

#[tokio::test]
async fn deadline_covers_retries() {
    let p = ProtocolKind::ChatCompletions;
    // the server never answers: idle timeouts would be retried 3 times without a deadline
    let m = MockServer::start(vec![Reply::Hang]).await;
    let c = client(registry(p, &m.url()), store_with_key("p")).with_retry(fast_retry());
    let req = ChatRequest {
        deadline: Some(Duration::from_millis(500)),
        idle_timeout: Some(Duration::from_millis(200)),
        ..text_request("p/m")
    };
    let started = Instant::now();
    let r = c.complete(req).await.unwrap_err();
    assert_eq!(r.kind, ErrorKind::Timeout, "{r}");
    assert!(started.elapsed() < Duration::from_secs(3));
    assert!(m.requests().len() <= 3, "{}", m.requests().len());
}

#[tokio::test]
async fn idle_timeout_per_request() {
    let p = ProtocolKind::ChatCompletions;
    // the provider's idle limit stays at the default 120 s
    let m = MockServer::start(vec![Reply::StallAfter(vec![chunk("При")])]).await;
    let c = client(registry(p, &m.url()), store_with_key("p"));
    let req = ChatRequest {
        idle_timeout: Some(Duration::from_millis(200)),
        ..text_request("p/m")
    };
    let started = Instant::now();
    let ev: Vec<Event> = c.stream(req).collect().await;
    assert!(started.elapsed() < Duration::from_secs(3));
    assert_eq!(ev[0], Event::TextDelta("При".into()));
    match ev.last() {
        Some(Event::Error(e)) => assert_eq!(e.kind, ErrorKind::Timeout, "{e}"),
        other => panic!("{other:?}"),
    }
}

#[tokio::test]
async fn model_repeats_one_character() {
    let p = ProtocolKind::ChatCompletions;
    // ADR 0003: qwen3.5:4b (MLX) streamed `000000…` until the proxy cut it at 180 s
    let m = MockServer::start(vec![Reply::Trickle {
        head: vec![chunk("{\"kind\": \"date\", \"date\": \"2026-12-1")],
        repeat: chunk("00"),
        gap: Duration::from_millis(1),
    }])
    .await;
    let c = client(registry(p, &m.url()), store_with_key("p"));
    let ev: Vec<Event> = c.stream(text_request("p/m")).collect().await;
    let text: String = ev
        .iter()
        .filter_map(|e| match e {
            Event::TextDelta(t) => Some(t.as_str()),
            _ => None,
        })
        .collect();
    match ev.last() {
        Some(Event::Error(e)) => {
            assert_eq!(e.kind, ErrorKind::DegenerateOutput, "{e}");
            assert_eq!(e.kind.as_str(), "degenerate_output");
        }
        other => panic!("{other:?}"),
    }
    assert!(
        text.len() < 400,
        "cut soon after the threshold: {}",
        text.len()
    );
    assert_eq!(m.requests().len(), 1, "not retried");
}

#[tokio::test]
async fn varied_long_text_passes() {
    let p = ProtocolKind::ChatCompletions;
    let words = "Сегодня встреча в 10:00, потом обед и созвон с командой по релизу. ";
    let mut sse_text = String::new();
    for i in 0..60 {
        sse_text.push_str(&chunk(&format!("{i}. {words}")));
    }
    // a long run of a separator under the threshold is fine too
    sse_text.push_str(&chunk(&"-".repeat(150)));
    sse_text.push_str(&format!(
        "data: {}\n\ndata: [DONE]\n\n",
        json!({"id": "x", "object": "chat.completion.chunk", "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]})
    ));
    let m = MockServer::start(vec![Reply::sse(&sse_text)]).await;
    let c = client(registry(p, &m.url()), store_with_key("p"));
    let a = c.complete(text_request("p/m")).await.unwrap();
    assert!(a.text.chars().count() > 3000);
}

/// OpenAI's 400 for a reasoning model that takes no sampling temperature.
fn temperature_rejected() -> Reply {
    Reply::status(
        400,
        &json!({"error": {
            "message": "Unsupported value: 'temperature' does not support 0 with this model. Only the default (1) value is supported.",
            "type": "invalid_request_error",
            "param": "temperature",
            "code": "unsupported_value"
        }})
        .to_string(),
    )
}

#[tokio::test]
async fn rejected_temperature_is_retried_without_it() {
    for proto in ProtocolKind::ALL {
        let m = MockServer::start(vec![
            temperature_rejected(),
            sse(proto),
            sse(proto),
            sse(proto),
        ])
        .await;
        let c = client(registry(proto, &m.url()), store_with_key("p"));
        let req = |model: &str| ChatRequest {
            temperature: Some(0.0),
            reasoning: Some(lh_models::Reasoning::Off),
            ..text_request(model)
        };
        for model in ["p/old", "p/old", "p/new"] {
            let ev: Vec<Event> = c.stream(req(model)).collect().await;
            assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)), "{ev:?}");
        }
        let b: Vec<Value> = m.requests().iter().map(|r| r.json()).collect();
        assert_eq!(b.len(), 4, "{proto}: one retry");
        assert_eq!(b[0]["temperature"], 0.0, "{proto}");
        assert!(b[1].get("temperature").is_none(), "{proto}: {}", b[1]);
        // the reasoning field stays: the error named temperature
        if proto != ProtocolKind::AnthropicMessages {
            assert_eq!(b[0].get("reasoning_effort"), b[1].get("reasoning_effort"));
            assert_eq!(b[0].get("reasoning"), b[1].get("reasoning"));
        }
        // remembered for this provider and model
        assert!(b[2].get("temperature").is_none(), "{proto}: {}", b[2]);
        // another model still gets it
        assert_eq!(b[3]["model"], "new");
        assert_eq!(b[3]["temperature"], 0.0, "{proto}: {}", b[3]);
    }
}

#[tokio::test]
async fn token_limit_renamed_for_chat_completions() {
    let p = ProtocolKind::ChatCompletions;
    let rejected = Reply::status(
        400,
        &json!({"error": {
            "message": "Unsupported parameter: 'max_tokens' is not supported with this model. Use 'max_completion_tokens' instead.",
            "type": "invalid_request_error",
            "param": "max_tokens",
            "code": "unsupported_parameter"
        }})
        .to_string(),
    );
    let m = MockServer::start(vec![rejected, sse(p), sse(p)]).await;
    let c = client(registry(p, &m.url()), store_with_key("p"));
    for _ in 0..2 {
        let ev: Vec<Event> = c.stream(limited("p/o9")).collect().await;
        assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)), "{ev:?}");
    }
    let b: Vec<Value> = m.requests().iter().map(|r| r.json()).collect();
    assert_eq!(b.len(), 3);
    assert_eq!(b[0]["max_tokens"], 300);
    for x in &b[1..] {
        assert!(x.get("max_tokens").is_none(), "{x}");
        assert_eq!(x["max_completion_tokens"], 300, "{x}");
        assert_eq!(x["temperature"], 0.0, "{x}");
    }
}

#[tokio::test]
async fn sampling_field_from_extra_is_never_dropped() {
    let p = ProtocolKind::ChatCompletions;
    let m = MockServer::start(vec![temperature_rejected(), sse(p)]).await;
    let c = client(registry(p, &m.url()), store_with_key("p"));
    let req = ChatRequest {
        extra: serde_json::from_value(json!({"temperature": 0.0})).unwrap(),
        ..text_request("p/m")
    };
    let e = c.complete(req).await.unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidRequest);
    assert_eq!(m.requests().len(), 1);
}

#[test]
fn degenerate_output_class() {
    assert_eq!(ErrorKind::DegenerateOutput.as_str(), "degenerate_output");
    assert!(!ErrorKind::DegenerateOutput.is_retryable());
}
