//! threads spec scenarios, end to end over HTTP with a scripted fake model.

use crate::common;

use common::{SseReader, is_end, types};
use lh_models::ErrorKind;
use lh_proto::{EventKind, ThreadList, ThreadStatus};

const M: &str = "fake/model";

#[tokio::test]
async fn create_and_list() {
    let h = common::start().await;
    let first = h.create().await;
    let second = h.create().await;
    h.say(&first.id, "hello", Some(M)).await;
    let list: ThreadList = h
        .get("/v1/threads")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let ids: Vec<_> = list.threads.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, [first.id.as_str(), second.id.as_str()]);
    assert_eq!(list.threads[0].title.as_deref(), Some("hello"));
    assert!(first.id < second.id, "time-ordered ids");
}

#[tokio::test]
async fn unknown_thread() {
    let h = common::start().await;
    let r = h.get("/v1/threads/0190-nope").send().await.unwrap();
    assert_eq!(r.status(), 404);
    let e: lh_proto::ApiError = r.json().await.unwrap();
    assert_eq!(e.error.code, "not_found");
    for path in ["/v1/threads/x/events", "/v1/threads/x/stream"] {
        assert_eq!(h.get(path).send().await.unwrap().status(), 404, "{path}");
    }
    let r = h
        .post("/v1/threads/x/messages")
        .json(&serde_json::json!({"text": "hi", "model": M}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 404);
}

#[tokio::test]
async fn successful_turn_journal() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "Привет?", Some(M)).await;
    h.calls.next().await.answer(&["При", "вет"]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert_eq!(
        types(&evs),
        [
            "user_message",
            "turn_started",
            "assistant_message",
            "turn_finished"
        ]
    );
    assert_eq!(evs.iter().map(|e| e.seq).collect::<Vec<_>>(), [1, 2, 3, 4]);
    match &evs[1].kind {
        EventKind::TurnStarted {
            model, user_seq, ..
        } => {
            assert_eq!(model, M);
            assert_eq!(*user_seq, 1);
        }
        k => panic!("{k:?}"),
    }
    match &evs[2].kind {
        EventKind::AssistantMessage { text, partial, .. } => {
            assert_eq!(text, "Привет");
            assert!(!partial);
        }
        k => panic!("{k:?}"),
    }
    match &evs[3].kind {
        EventKind::TurnFinished {
            stop_reason, usage, ..
        } => {
            assert_eq!(stop_reason, "end_turn");
            assert_eq!(usage.input_tokens, Some(10));
            assert_eq!(usage.output_tokens, Some(2));
        }
        k => panic!("{k:?}"),
    }
    assert_eq!(h.thread(&t.id).await.status, ThreadStatus::Idle);
}

#[tokio::test]
async fn failed_turn_journal() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "hi", Some(M)).await;
    h.calls.next().await.fail(ErrorKind::Auth, "bad key");
    let evs = h.wait_until(&t.id, is_end).await;
    assert_eq!(types(&evs), ["user_message", "turn_started", "turn_failed"]);
    match &evs[2].kind {
        EventKind::TurnFailed { class, message, .. } => {
            assert_eq!(class, "auth");
            assert_eq!(message, "bad key");
        }
        k => panic!("{k:?}"),
    }
    assert_eq!(h.thread(&t.id).await.status, ThreadStatus::Idle);
}

#[tokio::test]
async fn history_is_sent() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "Сколько будет 2+2?", Some(M)).await;
    let c1 = h.calls.next().await;
    assert_eq!(
        c1.messages(),
        [("user".into(), "Сколько будет 2+2?".into())]
    );
    c1.answer(&["4"]);
    h.wait_until(&t.id, is_end).await;
    h.say(&t.id, "А 3+3?", Some(M)).await;
    let c2 = h.calls.next().await;
    assert_eq!(c2.req.model, M);
    assert_eq!(
        c2.messages(),
        [
            ("user".to_string(), "Сколько будет 2+2?".to_string()),
            ("assistant".into(), "4".into()),
            ("user".into(), "А 3+3?".into()),
        ]
    );
}

#[tokio::test]
async fn no_model_configured() {
    let h = common::start().await;
    let t = h.create().await;
    let r = h
        .post(&format!("/v1/threads/{}/messages", t.id))
        .json(&serde_json::json!({"text": "hi"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 400);
    let e: lh_proto::ApiError = r.json().await.unwrap();
    assert_eq!(e.error.code, "invalid_request");
    assert!(
        e.error.message.contains("default_model"),
        "{}",
        e.error.message
    );
    assert!(h.events(&t.id).await.is_empty(), "nothing appended");
    assert!(!h.calls.pending().await);
}

#[tokio::test]
async fn queued_follow_up() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "first", Some(M)).await;
    let c1 = h.calls.next().await;
    c1.delta("one");
    let seq2 = h.say(&t.id, "second", Some(M)).await;
    assert_eq!(seq2, 3, "user_message appended while the turn runs");
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert!(!h.calls.pending().await, "second turn waits for the first");
    assert_eq!(h.thread(&t.id).await.status, ThreadStatus::Running);
    c1.answer(&[]);
    let c2 = h.calls.next().await;
    assert_eq!(
        c2.messages(),
        [
            ("user".to_string(), "first".to_string()),
            ("assistant".into(), "one".into()),
            ("user".into(), "second".into()),
        ]
    );
    c2.answer(&["two"]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert_eq!(
        types(&evs),
        [
            "user_message",
            "turn_started",
            "user_message",
            "assistant_message",
            "turn_finished",
            "turn_started",
            "assistant_message",
            "turn_finished"
        ]
    );
}

#[tokio::test]
async fn live_deltas_then_commit() {
    let h = common::start().await;
    let t = h.create().await;
    let seq = h.say(&t.id, "hi", Some(M)).await;
    let mut s = SseReader::open(&h, &t.id, seq).await;
    let c = h.calls.next().await;
    let (name, _) = s.next().await;
    assert_eq!(name, "turn_started");
    c.delta("При");
    c.delta("вет");
    let mut deltas = vec![];
    for _ in 0..2 {
        let (name, data) = s.next().await;
        assert_eq!(name, "text_delta");
        let d: lh_proto::TextDelta = serde_json::from_str(&data).unwrap();
        deltas.push(d.text);
    }
    assert_eq!(deltas, ["При", "вет"]);
    c.answer(&[]);
    let (name, data) = s.next().await;
    assert_eq!(name, "assistant_message");
    let e: lh_proto::ThreadEvent = serde_json::from_str(&data).unwrap();
    assert!(matches!(e.kind, EventKind::AssistantMessage { ref text, .. } if text == "Привет"));
    assert_eq!(s.next().await.0, "turn_finished");
    // deltas are ephemeral: the journal has none
    assert!(
        h.events(&t.id)
            .await
            .iter()
            .all(|e| e.kind.type_name() != "text_delta")
    );
}

#[tokio::test]
async fn reconnect_without_gaps() {
    let h = common::start().await;
    let t = h.create().await;
    // turn 1 → seq 1..4
    h.say(&t.id, "a", Some(M)).await;
    let mut s = SseReader::open(&h, &t.id, 0).await;
    h.calls.next().await.answer(&["x"]);
    let mut got = vec![];
    while got.len() < 3 {
        got.push(s.committed().await.seq);
    }
    assert_eq!(got, [1, 2, 3]);
    drop(s); // disconnect after seq 3; seq 4 (turn_finished) arrives while away
    h.wait_until(&t.id, is_end).await;
    // reconnect; a second turn runs while the backlog is being replayed
    let mut s = SseReader::open(&h, &t.id, 3).await;
    h.say(&t.id, "b", Some(M)).await;
    h.calls.next().await.answer(&["y"]);
    let mut seqs = vec![];
    while seqs.len() < 5 {
        seqs.push(s.committed().await.seq);
    }
    assert_eq!(
        seqs,
        [4, 5, 6, 7, 8],
        "every committed event after 3 exactly once"
    );
    // `Last-Event-ID` works as `after`
    let r = h
        .get(&format!("/v1/threads/{}/stream", t.id))
        .header("Last-Event-ID", "7")
        .send()
        .await
        .unwrap();
    let mut body = r.bytes_stream();
    use futures::StreamExt;
    let first = tokio::time::timeout(std::time::Duration::from_secs(5), body.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let text = String::from_utf8_lossy(&first);
    assert!(text.contains("id: 8") || text.contains("id:8"), "{text}");
    assert!(!text.contains("id: 7") && !text.contains("id:7"), "{text}");
}

#[tokio::test]
async fn stop_mid_answer() {
    let h = common::start().await;
    let t = h.create().await;
    let seq = h.say(&t.id, "hi", Some(M)).await;
    let mut s = SseReader::open(&h, &t.id, seq).await;
    let c = h.calls.next().await;
    c.delta("При");
    loop {
        if s.next().await.0 == "text_delta" {
            break;
        }
    }
    // queue a follow-up; stop must drop it
    h.say(&t.id, "queued", Some(M)).await;
    let r: lh_proto::Stopped = h
        .post(&format!("/v1/threads/{}/stop", t.id))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(r.stopped);
    let evs = h.wait_until(&t.id, is_end).await;
    let n = evs.len();
    assert!(
        matches!(&evs[n - 2].kind, EventKind::AssistantMessage { text, partial: true, .. } if text == "При"),
        "{:?}",
        evs[n - 2]
    );
    assert_eq!(evs[n - 1].kind.type_name(), "turn_stopped");
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    assert!(!h.calls.pending().await, "queued message did not start");
    assert_eq!(h.events(&t.id).await.len(), n);
    assert_eq!(h.thread(&t.id).await.status, ThreadStatus::Idle);
    // stopping an idle thread succeeds without changes
    let r: lh_proto::Stopped = h
        .post(&format!("/v1/threads/{}/stop", t.id))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(!r.stopped);
    assert_eq!(h.events(&t.id).await.len(), n);
    // posting again resumes: the new turn sees the stopped partial answer and both messages
    h.say(&t.id, "again", Some(M)).await;
    let c = h.calls.next().await;
    let roles: Vec<_> = c.messages().into_iter().map(|(r, _)| r).collect();
    assert_eq!(roles, ["user", "assistant", "user", "user"]);
}

#[tokio::test]
async fn setting_picked_up_without_restart() {
    let h = common::start().await;
    let t = h.create().await;
    let r = h
        .post(&format!("/v1/threads/{}/messages", t.id))
        .json(&serde_json::json!({"text": "hi"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 400);
    std::fs::create_dir_all(h.config()).unwrap();
    std::fs::write(
        h.config().join("settings.yaml"),
        "default_model: fake/from-settings\n",
    )
    .unwrap();
    h.say(&t.id, "hi", None).await;
    let c = h.calls.next().await;
    assert_eq!(c.req.model, "fake/from-settings");
}
