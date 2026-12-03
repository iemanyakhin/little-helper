//! daemon-insights scenarios and agent-loop "Revoking a thread-wide approval", end to end over
//! HTTP with the scripted fake model and the test tools.

use crate::common;

use common::is_end;
use lh_proto::{ActivityList, EventKind, PermissionsView, UsageReport};
use serde_json::json;

fn is_type(name: &'static str) -> impl Fn(&EventKind) -> bool {
    move |k| k.type_name() == name
}

/// One plain answer on `model` in a new thread (10 input, 2 output tokens).
async fn answer(h: &common::Harness, model: &str) -> String {
    let t = h.create().await;
    h.say(&t.id, "hi", Some(model)).await;
    h.calls.next().await.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
    t.id
}

/// daemon-insights "Tokens and cost per model" over HTTP.
#[tokio::test]
async fn tokens_and_cost_per_model() {
    let h = common::start().await;
    std::fs::create_dir_all(h.config()).unwrap();
    std::fs::write(
        h.config().join("settings.yaml"),
        "usage:\n  prices:\n    fake/a:\n      input: 2\n      output: 10\n",
    )
    .unwrap();
    answer(&h, "fake/a").await;
    answer(&h, "fake/a").await;
    answer(&h, "fake/b").await;
    let r: UsageReport = h
        .get("/v1/usage?days=7")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r.days, 7);
    let a = r.models.iter().find(|m| m.model == "fake/a").unwrap();
    assert_eq!(
        (
            a.totals.turns,
            a.totals.input_tokens,
            a.totals.output_tokens
        ),
        (2, 20, 4)
    );
    let want = (20.0 * 2.0 + 4.0 * 10.0) / 1e6;
    assert!((a.totals.cost_usd.unwrap() - want).abs() < 1e-12, "{a:?}");
    let b = r.models.iter().find(|m| m.model == "fake/b").unwrap();
    assert_eq!(b.totals.cost_usd, None);
    assert_eq!(r.unpriced, ["fake/b"]);
    assert_eq!(r.total.turns, 3);
    assert_eq!(r.per_day.len(), 1);
    assert_eq!(r.per_day[0].date, r.to);
    // bad window
    let resp = h.get("/v1/usage?days=0").send().await.unwrap();
    assert_eq!(resp.status(), 400);
}

/// daemon-insights "Turns of all threads, newest first".
#[tokio::test]
async fn turns_of_all_threads_newest_first() {
    let h = common::start().await;
    let a = h.create().await;
    h.say(&a.id, "time?", Some("fake/a")).await;
    h.calls
        .next()
        .await
        .call_tools(&[("c1", "time_now", json!({"tz": "UTC"}))]);
    h.calls.next().await.answer(&["noon"]);
    h.wait_until(&a.id, is_end).await;
    let b = h.create().await;
    h.say(&b.id, "hi", Some("fake/b")).await;
    h.calls
        .next()
        .await
        .fail(lh_models::ErrorKind::Auth, "no key");
    h.wait_until(&b.id, is_end).await;
    let r: ActivityList = h
        .get("/v1/activity?limit=10")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r.turns.len(), 2, "{r:#?}");
    assert_eq!(r.turns[0].thread_id, b.id);
    assert_eq!(r.turns[0].status, "failed");
    assert_eq!(r.turns[0].error_class.as_deref(), Some("auth"));
    assert_eq!(r.turns[1].thread_id, a.id);
    assert_eq!(r.turns[1].status, "finished");
    assert_eq!(r.turns[1].tool_calls, 1);
    assert_eq!(r.turns[1].input_tokens, Some(20));
    assert!(r.turns[1].finished_at.is_some());
    let one: ActivityList = h
        .get("/v1/activity?limit=1")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(one.turns.len(), 1);
    assert_eq!(one.turns[0].thread_id, b.id);
}

async fn grant_note_write(h: &common::Harness) -> String {
    let t = h.create().await;
    h.say(&t.id, "save one", Some("fake/a")).await;
    h.calls
        .next()
        .await
        .call_tools(&[("w1", "note_write", json!({"text": "one"}))]);
    h.wait_event(&t.id, is_type("approval_requested")).await;
    assert_eq!(h.approve(&t.id, "w1", "allow_thread").await, 200);
    h.calls.next().await.answer(&["saved"]);
    h.wait_until(&t.id, is_end).await;
    t.id
}

async fn permissions(h: &common::Harness) -> PermissionsView {
    h.get("/v1/permissions")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

/// daemon-insights "Thread-wide approval listed".
#[tokio::test]
async fn thread_wide_approval_listed() {
    let h = common::start().await;
    let t = grant_note_write(&h).await;
    let p = permissions(&h).await;
    assert_eq!(p.grants.len(), 1, "{p:#?}");
    assert_eq!(p.grants[0].thread_id, t);
    assert_eq!(p.grants[0].tool, "note_write");
    assert_eq!(
        p.grants[0].thread_title.as_deref(),
        h.thread(&t).await.title.as_deref()
    );
    let w = p.tools.iter().find(|x| x.name == "note_write").unwrap();
    assert_eq!(w.risk, lh_proto::Risk::Write);
    assert!(w.active && !w.always_ask);
    assert!(p.tools.iter().any(|x| x.name == "time_now"));
}

/// agent-loop "Revoked tool asks again".
#[tokio::test]
async fn revoked_tool_asks_again() {
    let h = common::start().await;
    let t = grant_note_write(&h).await;
    let r = h
        .post(&format!("/v1/threads/{t}/grants/note_write/revoke"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let body: lh_proto::GrantRevoked = r.json().await.unwrap();
    assert_eq!(body.tool, "note_write");
    assert!(permissions(&h).await.grants.is_empty());
    h.say(&t, "save two", Some("fake/a")).await;
    h.calls
        .next()
        .await
        .call_tools(&[("w2", "note_write", json!({"text": "two"}))]);
    let evs = h
        .wait_event(
            &t,
            |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == "w2"),
        )
        .await;
    assert!(evs.iter().any(|e| e.kind.type_name() == "grant_revoked"));
    // a new allow_thread grants it again
    assert_eq!(h.approve(&t, "w2", "allow_thread").await, 200);
    h.calls.next().await.answer(&["saved"]);
    h.wait_until(&t, is_end).await;
    assert_eq!(permissions(&h).await.grants.len(), 1);
}

/// agent-loop "Revoking a tool that is not granted".
#[tokio::test]
async fn revoking_a_tool_that_is_not_granted() {
    let h = common::start().await;
    let t = h.create().await;
    let r = h
        .post(&format!("/v1/threads/{}/grants/note_write/revoke", t.id))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 404);
    let e: serde_json::Value = r.json().await.unwrap();
    assert_eq!(e["error"]["code"], "not_found");
    assert!(h.events(&t.id).await.is_empty());
}
