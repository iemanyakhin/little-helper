//! Protocol adapters replayed against doc-derived fixtures (spec: model-providers).

mod common;

use common::*;
use lh_models::protocol::protocol;
use lh_models::{
    ChatRequest, ErrorKind, Event, ProtocolKind, ProviderConfig, StopReason, ToolCall, ToolChoice,
    Usage,
};
use reqwest::header::HeaderMap;
use serde_json::{Value, json};

const ALL: [ProtocolKind; 3] = ProtocolKind::ALL;

fn cfg(proto: ProtocolKind) -> ProviderConfig {
    ProviderConfig::new("p", proto, "https://example.invalid/base")
}

fn build(proto: ProtocolKind, req: &ChatRequest) -> Value {
    protocol(proto).build(req, "m-1", &cfg(proto)).body
}

/// Compare with `<proto>/<case>.request.json`; `LH_BLESS=1` rewrites the golden file.
fn golden(proto: ProtocolKind, case: &str, body: &Value) {
    let path = fixture(proto, &format!("{case}.request.json"));
    if std::env::var("LH_BLESS").is_ok_and(|v| v == "1") {
        std::fs::write(&path, serde_json::to_string_pretty(body).unwrap() + "\n").unwrap();
    }
    let want: Value = serde_json::from_str(&read_fixture(proto, &format!("{case}.request.json")))
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(body, &want, "{} differs from golden", path.display());
}

fn tool_call_events() -> Vec<Event> {
    vec![
        Event::TextDelta("Сейчас узнаю.".into()),
        Event::ToolCall(ToolCall {
            id: String::new(),
            name: "time_now".into(),
            args: json!({"tz": "Europe/Moscow"}),
        }),
        Event::Usage(Usage {
            input_tokens: Some(30),
            output_tokens: Some(9),
        }),
        Event::Done(StopReason::ToolUse),
    ]
}

macro_rules! per_protocol {
    ($($suffix:ident => $proto:expr),* $(,)?) => { $(
        mod $suffix {
            use super::*;
            const P: ProtocolKind = $proto;

            #[test]
            fn plain_text_answer() {
                let ev = parse_fixture(P, "text.sse", &text_request("p/m"));
                assert_eq!(
                    ev,
                    [
                        Event::TextDelta("При".into()),
                        Event::TextDelta("вет".into()),
                        Event::Usage(Usage { input_tokens: Some(12), output_tokens: Some(5) }),
                        Event::Done(StopReason::EndTurn),
                    ]
                );
                let text: String = ev
                    .iter()
                    .filter_map(|e| match e { Event::TextDelta(t) => Some(t.as_str()), _ => None })
                    .collect();
                assert_eq!(text, "Привет");
            }

            #[test]
            fn tool_call() {
                let ev = parse_fixture(P, "tool_call.sse", &text_request("p/m"));
                let calls: Vec<_> = ev.iter().filter(|e| matches!(e, Event::ToolCall(_))).collect();
                assert_eq!(calls.len(), 1);
                let Event::ToolCall(c) = calls[0] else { unreachable!() };
                assert_eq!(c.name, "time_now");
                assert_eq!(c.args, json!({"tz": "Europe/Moscow"}));
                assert!(!c.id.is_empty());
                assert_eq!(ev.last(), Some(&Event::Done(StopReason::ToolUse)));
                assert_eq!(without_ids(ev), tool_call_events());
            }

            #[test]
            fn tool_result_round_trip() {
                golden(P, "tool_result", &build(P, &round_trip_request("p/m")));
            }

            #[test]
            fn plain_request_golden() {
                golden(P, "text", &build(P, &text_request("p/m")));
            }

            #[test]
            fn structured_request_golden() {
                let req = ChatRequest {
                    response_schema: Some(kind_schema()),
                    ..ChatRequest::user("p/m", "Какой сегодня тип дня?")
                };
                golden(P, "structured", &build(P, &req));
            }

            #[test]
            fn context_too_long() {
                let body = read_fixture(P, "context_length.json");
                let e = protocol(P).classify(400, &HeaderMap::new(), &body);
                assert_eq!(e.kind, ErrorKind::ContextLength, "{e}");
            }

            #[test]
            fn keep_alive_comments() {
                let text = read_fixture(P, "text.sse");
                let with_comments = text.replace("\n\n", "\n\n: OPENROUTER PROCESSING\n\n");
                let req = text_request("p/m");
                assert_eq!(parse_text(P, &with_comments, &req), parse_text(P, &text, &req));
            }

            #[test]
            fn unknown_events_are_ignored() {
                let text = read_fixture(P, "text.sse");
                let noisy = format!(
                    "event: future_event\ndata: {{\"type\":\"future_event\",\"x\":1}}\n\n{}",
                    text.replacen("\n\n", "\n\nevent: x.y\ndata: not json\n\n", 1)
                );
                let req = text_request("p/m");
                assert_eq!(parse_text(P, &noisy, &req), parse_text(P, &text, &req));
            }

            #[test]
            fn truncated_stream_is_a_network_error() {
                let text = read_fixture(P, "text.sse");
                let cut = &text[..text.find("вет").unwrap()];
                let ev = parse_text(P, cut, &text_request("p/m"));
                match ev.last() {
                    Some(Event::Error(e)) => assert_eq!(e.kind, ErrorKind::Network),
                    other => panic!("{other:?}"),
                }
            }
        }
    )* };
}

per_protocol! {
    openai_responses => ProtocolKind::OpenaiResponses,
    anthropic_messages => ProtocolKind::AnthropicMessages,
    chat_completions => ProtocolKind::ChatCompletions,
}

#[test]
fn same_events_from_every_protocol() {
    let req = text_request("p/m");
    for case in ["text.sse", "tool_call.sse"] {
        let seqs: Vec<Vec<Event>> = ALL
            .iter()
            .map(|p| without_ids(parse_fixture(*p, case, &req)))
            .collect();
        assert_eq!(seqs[0], seqs[1], "{case}: responses vs anthropic");
        assert_eq!(seqs[0], seqs[2], "{case}: responses vs chat");
    }
}

#[test]
fn named_tool_choice() {
    let req = ChatRequest {
        tools: vec![time_now_tool()],
        tool_choice: Some(ToolChoice::Tool("time_now".into())),
        ..ChatRequest::user("p/m", "Который час?")
    };
    assert_eq!(
        build(ProtocolKind::OpenaiResponses, &req)["tool_choice"],
        json!({"type": "function", "name": "time_now"})
    );
    assert_eq!(
        build(ProtocolKind::AnthropicMessages, &req)["tool_choice"],
        json!({"type": "tool", "name": "time_now"})
    );
    assert_eq!(
        build(ProtocolKind::ChatCompletions, &req)["tool_choice"],
        json!({"type": "function", "function": {"name": "time_now"}})
    );
    let req = ChatRequest {
        tool_choice: Some(ToolChoice::Required),
        ..req
    };
    assert_eq!(
        build(ProtocolKind::AnthropicMessages, &req)["tool_choice"],
        json!({"type": "any"})
    );
    assert_eq!(
        build(ProtocolKind::ChatCompletions, &req)["tool_choice"],
        json!("required")
    );
}

#[test]
fn endpoints_and_auth_headers() {
    let k = lh_models::Secret::new(TEST_KEY);
    let r = |p: ProtocolKind| protocol(p).build(&text_request("p/m"), "m-1", &cfg(p));
    assert_eq!(
        r(ProtocolKind::OpenaiResponses).url,
        "https://example.invalid/base/responses"
    );
    assert_eq!(
        r(ProtocolKind::AnthropicMessages).url,
        "https://example.invalid/base/v1/messages"
    );
    assert_eq!(
        r(ProtocolKind::ChatCompletions).url,
        "https://example.invalid/base/chat/completions"
    );
    assert!(
        r(ProtocolKind::AnthropicMessages)
            .headers
            .contains(&("anthropic-version".into(), "2023-06-01".into()))
    );
    assert_eq!(
        protocol(ProtocolKind::AnthropicMessages).auth(&k),
        ("x-api-key", TEST_KEY.to_string())
    );
    assert_eq!(
        protocol(ProtocolKind::ChatCompletions).auth(&k),
        ("authorization", format!("Bearer {TEST_KEY}"))
    );
    // credentials are never part of the built request
    for p in ALL {
        assert!(!format!("{:?}", r(p)).contains(TEST_KEY));
    }
}

#[test]
fn extra_fields_are_merged() {
    let mut req = text_request("p/m");
    req.extra
        .insert("reasoning".into(), json!({"effort": "low"}));
    for p in ALL {
        assert_eq!(build(p, &req)["reasoning"], json!({"effort": "low"}));
    }
}

#[test]
fn anthropic_structured_output_uses_emit_result_tool() {
    let req = ChatRequest {
        response_schema: Some(kind_schema()),
        ..ChatRequest::user("p/m", "x")
    };
    let ev = parse_fixture(
        ProtocolKind::AnthropicMessages,
        "structured_valid.sse",
        &req,
    );
    assert_eq!(ev[0], Event::TextDelta(r#"{"kind":"weekday"}"#.into()));
    assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)));
}

#[test]
fn error_chunk_mid_stream() {
    let ev = parse_fixture(
        ProtocolKind::ChatCompletions,
        "openrouter_error_midstream.sse",
        &text_request("p/m"),
    );
    assert_eq!(ev[0], Event::TextDelta("При".into()));
    assert_eq!(ev.len(), 2, "{ev:?}");
    match &ev[1] {
        Event::Error(e) => {
            assert_eq!(e.kind, ErrorKind::Server);
            assert!(e.message.contains("upstream"), "{e}");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn finish_reason_error_without_error_object() {
    let text = "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"a\"},\"finish_reason\":null}]}\n\n\
                data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"error\"}]}\n\n";
    let ev = parse_text(ProtocolKind::ChatCompletions, text, &text_request("p/m"));
    assert!(
        matches!(&ev[1], Event::Error(e) if e.kind == ErrorKind::Server),
        "{ev:?}"
    );
}

#[test]
fn openrouter_keepalive_fixture_matches_plain_text() {
    let req = text_request("p/m");
    assert_eq!(
        parse_fixture(
            ProtocolKind::ChatCompletions,
            "openrouter_keepalive.sse",
            &req
        ),
        parse_fixture(ProtocolKind::ChatCompletions, "text.sse", &req)
    );
}

#[test]
fn anthropic_error_event_mid_stream() {
    let ev = parse_fixture(
        ProtocolKind::AnthropicMessages,
        "overloaded_midstream.sse",
        &text_request("p/m"),
    );
    assert_eq!(ev[0], Event::TextDelta("При".into()));
    assert!(
        matches!(&ev[1], Event::Error(e) if e.kind == ErrorKind::Server),
        "{ev:?}"
    );
}

#[test]
fn invalid_tool_arguments_are_invalid_output() {
    let text = read_fixture(ProtocolKind::ChatCompletions, "tool_call.sse")
        .replace(r#"\"Europe/Moscow\"}"#, r#"\"Europe/Mosc"#);
    let ev = parse_text(ProtocolKind::ChatCompletions, &text, &text_request("p/m"));
    match ev.last() {
        Some(Event::Error(e)) => {
            assert_eq!(e.kind, ErrorKind::InvalidOutput);
            assert!(e.raw.as_deref().unwrap().contains("Europe/Mosc"));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn strict_mode_only_for_closed_schemas() {
    let mut schema = kind_schema();
    let req = |s: &Value| ChatRequest {
        response_schema: Some(s.clone()),
        ..ChatRequest::user("p/m", "x")
    };
    assert_eq!(
        build(ProtocolKind::OpenaiResponses, &req(&schema))["text"]["format"]["strict"],
        false
    );
    schema["additionalProperties"] = json!(false);
    assert_eq!(
        build(ProtocolKind::OpenaiResponses, &req(&schema))["text"]["format"]["strict"],
        true
    );
    assert_eq!(
        build(ProtocolKind::ChatCompletions, &req(&schema))["response_format"]["json_schema"]["strict"],
        true
    );
}

/// Live recordings from OpenRouter (task 6.2) parse into the same event shapes as the
/// doc-derived fixtures.
mod live_openrouter {
    use super::*;
    const P: ProtocolKind = ProtocolKind::ChatCompletions;

    #[test]
    fn live_text() {
        let ev = parse_fixture(P, "live_openrouter_text.sse", &text_request("p/m"));
        assert!(
            ev.iter()
                .any(|e| matches!(e, Event::TextDelta(t) if !t.is_empty())),
            "{ev:?}"
        );
        assert_eq!(ev.last(), Some(&Event::Done(StopReason::EndTurn)), "{ev:?}");
    }

    #[test]
    fn live_tool_call() {
        let ev = parse_fixture(P, "live_openrouter_tool_call.sse", &text_request("p/m"));
        let calls: Vec<_> = ev
            .iter()
            .filter(|e| matches!(e, Event::ToolCall(_)))
            .collect();
        assert_eq!(calls.len(), 1, "{ev:?}");
        let Event::ToolCall(c) = calls[0] else {
            unreachable!()
        };
        assert_eq!(c.name, "time_now");
        assert!(c.args.get("tz").is_some(), "{:?}", c.args);
        assert_eq!(ev.last(), Some(&Event::Done(StopReason::ToolUse)), "{ev:?}");
    }

    #[test]
    fn live_structured() {
        let ev = parse_fixture(P, "live_openrouter_structured.sse", &text_request("p/m"));
        let text: String = ev
            .iter()
            .filter_map(|e| match e {
                Event::TextDelta(t) => Some(t.as_str()),
                _ => None,
            })
            .collect();
        let v: serde_json::Value = serde_json::from_str(&text).expect("JSON answer");
        assert!(v.get("kind").is_some(), "{v}");
    }
}
