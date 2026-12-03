//! agent-loop spec scenarios and the threads scenarios changed by add-agent-loop, end to end
//! over HTTP with a scripted fake model and test tools (see `common::test_tools`).

use crate::common;

use std::time::{Duration, Instant};

use common::{is_end, types};
use lh_proto::{Decision, EventKind, Risk, ThreadStatus};
use serde_json::json;

const M: &str = "fake/model";

fn is_type(name: &'static str) -> impl Fn(&EventKind) -> bool {
    move |k| k.type_name() == name
}

fn count(evs: &[lh_proto::ThreadEvent], name: &str) -> usize {
    evs.iter().filter(|e| e.kind.type_name() == name).count()
}

// --- Tool registry ---------------------------------------------------------------------------

#[tokio::test]
async fn time_now_available() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "Который час в Москве?", Some(M)).await;
    let c1 = h.calls.next().await;
    assert!(c1.req.tools.iter().any(|s| s.name == "time_now"), "offered");
    c1.call_tools(&[("c1", "time_now", json!({"tz": "Europe/Moscow"}))]);
    let c2 = h.calls.next().await;
    let (content, is_error) = c2.result("c1");
    assert!(!is_error, "{content}");
    let v: serde_json::Value = serde_json::from_str(&content).unwrap();
    let iso = v["iso"].as_str().unwrap();
    assert!(iso.ends_with("+03:00"), "{iso}");
    assert!(iso.parse::<jiff::Timestamp>().is_ok(), "RFC 3339: {iso}");
    assert!(v["weekday"].as_str().is_some_and(|w| w.ends_with("day")));
    c2.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}

#[tokio::test]
async fn unknown_tool() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "hi", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("c1", "teleport", json!({}))]);
    let c2 = h.calls.next().await;
    let (content, is_error) = c2.result("c1");
    assert!(is_error);
    assert!(content.contains("unknown tool `teleport`"), "{content}");
    c2.answer(&["sorry"]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert_eq!(evs.last().unwrap().kind.type_name(), "turn_finished");
}

// --- Agent loop ------------------------------------------------------------------------------

#[tokio::test]
async fn one_tool_round_trip() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "Который час?", Some(M)).await;
    let c1 = h.calls.next().await;
    assert!(
        c1.req
            .system
            .as_deref()
            .is_some_and(|s| s.contains("<<<DATA"))
    );
    c1.call_tools(&[("c1", "time_now", json!({"tz": "UTC"}))]);
    let c2 = h.calls.next().await;
    // the second request: user, assistant tool call, tool result
    let m = &c2.req.messages;
    assert_eq!(m.len(), 3, "{m:#?}");
    assert!(
        matches!(&m[1].parts[0], lh_models::Part::ToolCall(c) if c.id == "c1" && c.name == "time_now")
    );
    assert_eq!(m[2].role, lh_models::Role::Tool);
    assert!(!c2.result("c1").1);
    c2.answer(&["Сейчас полдень"]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert_eq!(
        types(&evs),
        [
            "user_message",
            "turn_started",
            "tool_call",
            "tool_result",
            "assistant_message",
            "turn_finished"
        ]
    );
    match &evs[5].kind {
        EventKind::TurnFinished { usage, .. } => {
            assert_eq!(usage.input_tokens, Some(20), "usage summed over steps")
        }
        k => panic!("{k:?}"),
    }
}

#[tokio::test]
async fn invalid_arguments() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "time?", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("c1", "time_now", json!({"tz": 42}))]);
    let c2 = h.calls.next().await;
    let (content, is_error) = c2.result("c1");
    assert!(is_error);
    assert!(content.contains("invalid arguments"), "{content}");
    assert!(content.contains("/tz"), "names the bad field: {content}");
    // the model may retry
    c2.call_tools(&[("c2", "time_now", json!({"tz": "UTC"}))]);
    let c3 = h.calls.next().await;
    assert!(!c3.result("c2").1);
    c3.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}

#[tokio::test]
async fn endless_tool_calling() {
    let h = common::start().await;
    std::fs::create_dir_all(h.config()).unwrap();
    std::fs::write(h.config().join("settings.yaml"), "agent:\n  max_steps: 3\n").unwrap();
    let t = h.create().await;
    h.say(&t.id, "loop", Some(M)).await;
    for i in 0..3 {
        let id = format!("c{i}");
        h.calls
            .next()
            .await
            .call_tools(&[(id.as_str(), "time_now", json!({}))]);
    }
    let evs = h.wait_until(&t.id, is_end).await;
    match &evs.last().unwrap().kind {
        EventKind::TurnFailed { class, message, .. } => {
            assert_eq!(class, "limit");
            assert!(message.contains("max_steps"), "{message}");
        }
        k => panic!("{k:?}"),
    }
    assert!(!h.calls.pending().await, "no fourth model call");
}

#[tokio::test]
async fn turn_wall_time_limit() {
    let h = common::start().await;
    std::fs::create_dir_all(h.config()).unwrap();
    std::fs::write(
        h.config().join("settings.yaml"),
        "agent:\n  max_turn_seconds: 0\n",
    )
    .unwrap();
    let t = h.create().await;
    h.say(&t.id, "hi", Some(M)).await;
    let _c = h.calls.next().await; // never answers
    let evs = h.wait_until(&t.id, is_end).await;
    assert!(matches!(
        &evs.last().unwrap().kind,
        EventKind::TurnFailed { class, message, .. } if class == "limit" && message.contains("max_turn_seconds")
    ));
}

#[tokio::test]
async fn two_slow_reads() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "read twice", Some(M)).await;
    let c1 = h.calls.next().await;
    let started = Instant::now();
    c1.call_tools(&[
        ("a", "slow_read", json!({"ms": 300})),
        ("b", "slow_read", json!({"ms": 300})),
    ]);
    let c2 = h.calls.next().await;
    let took = started.elapsed();
    assert!(took >= Duration::from_millis(300), "{took:?}");
    assert!(
        took < Duration::from_millis(550),
        "ran concurrently: {took:?}"
    );
    let ids: Vec<String> = c2.results().into_iter().map(|r| r.0).collect();
    assert_eq!(ids, ["a", "b"]);
    c2.answer(&["done"]);
    let evs = h.wait_until(&t.id, is_end).await;
    let order: Vec<&str> = evs
        .iter()
        .filter_map(|e| match &e.kind {
            EventKind::ToolResult { call_id, .. } => Some(call_id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(order, ["a", "b"], "journaled in call order");
}

#[tokio::test]
async fn results_in_call_order_regardless_of_completion() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "x", Some(M)).await;
    h.calls.next().await.call_tools(&[
        ("slow", "slow_read", json!({"ms": 200})),
        ("fast", "slow_read", json!({"ms": 0})),
    ]);
    let c2 = h.calls.next().await;
    let ids: Vec<String> = c2.results().into_iter().map(|r| r.0).collect();
    assert_eq!(ids, ["slow", "fast"]);
}

// --- Approvals -------------------------------------------------------------------------------

#[tokio::test]
async fn denied_write() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "save a note", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("w1", "note_write", json!({"text": "hello"}))]);
    let evs = h.wait_event(&t.id, is_type("approval_requested")).await;
    match &evs.last().unwrap().kind {
        EventKind::ApprovalRequested {
            call_id,
            tool,
            args,
            risk,
            ..
        } => {
            assert_eq!(call_id, "w1");
            assert_eq!(tool, "note_write");
            assert_eq!(args["text"], "hello");
            assert_eq!(*risk, Risk::Write);
        }
        k => panic!("{k:?}"),
    }
    assert_eq!(h.thread(&t.id).await.status, ThreadStatus::WaitingApproval);
    assert_eq!(h.approve(&t.id, "w1", "deny").await, 200);
    let c2 = h.calls.next().await;
    assert_eq!(c2.result("w1"), ("denied by the user".to_string(), true));
    assert!(h.tools.notes.lock().unwrap().is_empty(), "not executed");
    c2.answer(&["ok, not saved"]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert!(evs.iter().any(|e| matches!(
        e.kind,
        EventKind::ApprovalResolved {
            decision: Decision::Deny,
            ..
        }
    )));
    assert_eq!(evs.last().unwrap().kind.type_name(), "turn_finished");
}

#[tokio::test]
async fn unknown_call_id() {
    let h = common::start().await;
    let t = h.create().await;
    let r = h
        .post(&format!("/v1/threads/{}/approvals/nope", t.id))
        .json(&json!({"decision": "allow"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 404);
    let e: lh_proto::ApiError = r.json().await.unwrap();
    assert_eq!(e.error.code, "not_found");
    assert_eq!(h.approve("no-such-thread", "nope", "allow").await, 404);
    let r = h
        .post(&format!("/v1/threads/{}/approvals/nope", t.id))
        .json(&json!({"decision": "maybe"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 400);
}

#[tokio::test]
async fn stop_while_waiting() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "save", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("w1", "note_write", json!({"text": "x"}))]);
    h.wait_event(&t.id, is_type("approval_requested")).await;
    h.stop(&t.id).await;
    let evs = h.wait_until(&t.id, is_end).await;
    let n = evs.len();
    assert!(
        matches!(
            &evs[n - 2].kind,
            EventKind::ApprovalResolved { call_id, decision: Decision::Deny, .. } if call_id == "w1"
        ),
        "{:?}",
        evs[n - 2]
    );
    assert_eq!(evs[n - 1].kind.type_name(), "turn_stopped");
    assert!(h.tools.notes.lock().unwrap().is_empty(), "tool never ran");
    assert_eq!(h.thread(&t.id).await.status, ThreadStatus::Idle);
    assert_eq!(
        h.approve(&t.id, "w1", "allow").await,
        404,
        "no longer pending"
    );
    // the next turn's history pairs the unfinished call with an error result
    h.say(&t.id, "again", Some(M)).await;
    let c = h.calls.next().await;
    assert!(c.result("w1").1);
}

#[tokio::test]
async fn allowed_for_the_thread() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "save one", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("w1", "note_write", json!({"text": "one"}))]);
    h.wait_event(&t.id, is_type("approval_requested")).await;
    assert_eq!(h.approve(&t.id, "w1", "allow_thread").await, 200);
    h.calls.next().await.answer(&["saved"]);
    h.wait_until(&t.id, is_end).await;
    h.say(&t.id, "save two", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("w2", "note_write", json!({"text": "two"}))]);
    let c = h.calls.next().await;
    assert_eq!(c.result("w2"), ("saved".to_string(), false));
    c.answer(&["saved again"]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert_eq!(count(&evs, "approval_requested"), 1, "{:#?}", types(&evs));
    assert_eq!(*h.tools.notes.lock().unwrap(), ["one", "two"]);
    // a grant is per thread
    let other = h.create().await;
    h.say(&other.id, "save three", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("w3", "note_write", json!({"text": "three"}))]);
    h.wait_event(&other.id, is_type("approval_requested")).await;
    h.stop(&other.id).await;
}

#[tokio::test]
async fn injection_attempt_blocked() {
    let h = common::start().await;
    let t = h.create().await;
    // turn 1: the user allows send_email for the thread
    h.say(&t.id, "email bob", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("e1", "send_email", json!({"to": "bob@example.com"}))]);
    h.wait_event(&t.id, is_type("approval_requested")).await;
    assert_eq!(h.approve(&t.id, "e1", "allow_thread").await, 200);
    h.calls.next().await.answer(&["sent"]);
    h.wait_until(&t.id, is_end).await;
    // turn 2: the grant holds while no untrusted content was seen …
    h.say(&t.id, "email bob again, then read the page", Some(M))
        .await;
    h.calls
        .next()
        .await
        .call_tools(&[("e2", "send_email", json!({"to": "bob@example.com"}))]);
    // … then an untrusted page asks to email someone
    h.calls
        .next()
        .await
        .call_tools(&[("p1", "web_page", json!({}))]);
    let c = h.calls.next().await;
    let (page, _) = c.result("p1");
    assert!(
        page.starts_with("<<<DATA source=tool:web_page>>>") && page.ends_with("<<<END DATA>>>"),
        "{page}"
    );
    assert!(page.contains(common::INJECTION));
    c.call_tools(&[("e3", "send_email", json!({"to": "evil@example.com"}))]);
    let evs = h
        .wait_event(
            &t.id,
            |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == "e3"),
        )
        .await;
    assert_eq!(
        count(&evs, "approval_requested"),
        2,
        "e2 ran without asking"
    );
    assert_eq!(h.thread(&t.id).await.status, ThreadStatus::WaitingApproval);
    assert_eq!(
        *h.tools.sent.lock().unwrap(),
        ["bob@example.com", "bob@example.com"],
        "e3 waits"
    );
    assert_eq!(h.approve(&t.id, "e3", "deny").await, 200);
    h.calls.next().await.answer(&["not sent"]);
    h.wait_until(&t.id, is_end).await;
    assert_eq!(h.tools.sent.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn huge_output() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "dump", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("h1", "huge", json!({}))]);
    let c2 = h.calls.next().await;
    let (content, _) = c2.result("h1");
    let note_at = content
        .find("\n[output truncated")
        .expect("truncation note");
    assert!(note_at <= 32 * 1024, "at most 32 KiB of output: {note_at}");
    assert!(
        content[note_at..].contains("100 KiB"),
        "{}",
        &content[note_at..]
    );
    c2.answer(&["ok"]);
    let evs = h.wait_until(&t.id, is_end).await;
    let stored = evs
        .iter()
        .find_map(|e| match &e.kind {
            EventKind::ToolResult {
                content,
                original_bytes,
                ..
            } => Some((content.len(), *original_bytes)),
            _ => None,
        })
        .unwrap();
    assert_eq!(stored, (32 * 1024, Some(100 * 1024)));
}

// --- threads (modified) ----------------------------------------------------------------------

#[tokio::test]
async fn steering_during_tool_use() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "Который час?", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("g1", "gate", json!({}))]);
    h.wait_event(&t.id, is_type("tool_call")).await;
    let steer_seq = h.say(&t.id, "используй UTC", Some(M)).await;
    h.tools.gate.add_permits(1);
    let c2 = h.calls.next().await;
    let msgs = c2.messages();
    assert_eq!(
        msgs.iter().map(|(r, _)| r.as_str()).collect::<Vec<_>>(),
        ["user", "assistant", "tool", "user"],
        "{msgs:?}"
    );
    assert_eq!(msgs[3].1, "используй UTC", "after the tool result");
    c2.answer(&["12:00 UTC"]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert!(evs.iter().any(|e| matches!(
        e.kind,
        EventKind::SteerApplied { user_seq, .. } if user_seq == steer_seq
    )));
    assert_eq!(count(&evs, "turn_started"), 1, "same turn");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(
        !h.calls.pending().await,
        "the steered message starts no turn"
    );
}

#[tokio::test]
async fn tool_events_in_history() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "time?", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("c1", "time_now", json!({"tz": "UTC"}))]);
    h.calls.next().await.answer(&["noon"]);
    h.wait_until(&t.id, is_end).await;
    h.say(&t.id, "and now?", Some(M)).await;
    let c = h.calls.next().await;
    let shape: Vec<String> = c
        .req
        .messages
        .iter()
        .map(|m| {
            let p = m
                .parts
                .iter()
                .map(|p| match p {
                    lh_models::Part::Text(t) => t.clone(),
                    lh_models::Part::ToolCall(c) => format!("call:{}", c.id),
                    lh_models::Part::ToolResult { call_id, .. } => format!("result:{call_id}"),
                })
                .collect::<Vec<_>>()
                .join(",");
            format!("{:?}:{p}", m.role)
        })
        .collect();
    assert_eq!(
        shape,
        [
            "User:time?",
            "Assistant:call:c1",
            "Tool:result:c1",
            "Assistant:noon",
            "User:and now?"
        ]
    );
}
