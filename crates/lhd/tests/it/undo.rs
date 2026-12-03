//! Change undoable-actions: group A/B tools run without a card and can be undone, asking calls
//! of one step make one card, project grants, undo errors (spec: agent-loop and the tool specs).

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use common::{Harness, is_end};
use lh_proto::{EventKind, ThreadEvent, UndoEntry};
use serde_json::{Value, json};

const M: &str = "fake/m";

/// 2026-12-01T09:48 Europe/Moscow.
fn tuesday_us() -> i64 {
    "2026-12-01T06:48:00Z"
        .parse::<jiff::Timestamp>()
        .unwrap()
        .as_microsecond()
}

struct H {
    h: Harness,
    clock: Arc<AtomicI64>,
}

async fn start() -> H {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let home = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(home.join("config")).unwrap();
    std::fs::write(
        home.join("config/settings.yaml"),
        format!(
            "memory:\n  engine: sqlite\n  extract: false\ntime:\n  tz: Europe/Moscow\ndefault_model: fake/m\nprojects:\n  root: \"{}\"\nmodules:\n  productivity:\n    enabled: true\n    goals: true\n",
            home.join("Projects").display()
        ),
    )
    .unwrap();
    let clock = Arc::new(AtomicI64::new(tuesday_us()));
    let c = clock.clone();
    let (model, calls) = common::fake_model();
    let h = common::start_opts(dir, common::test_tools, model, calls, move |mut o| {
        o.clock = Arc::new(move || c.load(Ordering::SeqCst));
        o
    })
    .await;
    H { h, clock }
}

fn done(evs: &[ThreadEvent]) -> Vec<(String, String, Option<String>)> {
    evs.iter()
        .filter_map(|e| match &e.kind {
            EventKind::ActionDone {
                tool,
                summary,
                undo_id,
                ..
            } => Some((tool.clone(), summary.clone(), undo_id.clone())),
            _ => None,
        })
        .collect()
}

fn asked(evs: &[ThreadEvent]) -> usize {
    evs.iter()
        .filter(|e| matches!(e.kind, EventKind::ApprovalRequested { .. }))
        .count()
}

async fn undo(h: &Harness, id: &str) -> (u16, Value) {
    let r = h.post(&format!("/v1/undo/{id}")).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

async fn get(h: &Harness, path: &str) -> (u16, Value) {
    let r = h.get(path).send().await.unwrap();
    (r.status().as_u16(), r.json().await.unwrap_or(Value::Null))
}

/// Run one turn: the model calls `calls` in one answer, then answers "ok".
async fn turn(
    h: &Harness,
    thread: &str,
    say: &str,
    calls: &[(&str, &str, Value)],
) -> Vec<ThreadEvent> {
    h.say(thread, say, Some(M)).await;
    h.calls.next().await.call_tools(calls);
    h.calls.next().await.answer(&["ok"]);
    h.wait_until(thread, is_end).await
}

fn id_in(result: &str, key: &str) -> String {
    let v: Value = serde_json::from_str(result).unwrap();
    v[key].as_str().unwrap().to_string()
}

/// agent-loop "Undoable action runs without a card", "Undo removes what the action added".
#[tokio::test]
async fn undoable_action_runs_without_a_card_and_undo_removes_it() {
    let H { h, .. } = start().await;
    let t = h.create().await;
    h.say(&t.id, "запиши купить хлеб, задачу и напомни", Some(M))
        .await;
    h.calls.next().await.call_tools(&[
        ("i1", "inbox_add", json!({"text": "купить хлеб"})),
        ("t1", "task_add", json!({"title": "Позвонить Олегу"})),
        (
            "r1",
            "reminder_add",
            json!({"text": "написать Ивану", "when": "завтра в 10"}),
        ),
    ]);
    let c = h.calls.next().await;
    let item = id_in(&c.result("i1").0, "id");
    let task = id_in(&c.result("t1").0, "id");
    let rem = id_in(&c.result("r1").0, "id");
    c.answer(&["Готово"]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert_eq!(asked(&evs), 0, "no cards");
    let d = done(&evs);
    assert_eq!(d.len(), 3, "{d:?}");
    assert_eq!(d[0].1, "Записал во «Входящие»: купить хлеб");
    assert_eq!(d[1].1, "Добавил дело «Позвонить Олегу»");
    assert!(d[2].1.starts_with("Напомню "), "{}", d[2].1);
    let list: lh_proto::UndoList = h
        .get(&format!("/v1/undo?thread_id={}", t.id))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list.entries.len(), 3);
    let e = &list.entries[0];
    let created = e.created_at.parse::<jiff::Timestamp>().unwrap();
    let expires = e.expires_at.parse::<jiff::Timestamp>().unwrap();
    assert_eq!(expires.as_second() - created.as_second(), 3600);
    for (_, _, id) in &d {
        let (s, v) = undo(&h, id.as_deref().unwrap()).await;
        assert_eq!(s, 200, "{v}");
        let e: UndoEntry = serde_json::from_value(v).unwrap();
        assert!(e.undone_at.is_some());
    }
    assert_eq!(get(&h, &format!("/v1/inbox/{item}")).await.0, 404);
    assert_eq!(get(&h, &format!("/v1/tasks/{task}")).await.0, 404);
    let (_, r) = get(&h, &format!("/v1/reminders/{rem}")).await;
    assert_eq!(r["status"], "cancelled", "{r}");
    let evs = h.events(&t.id).await;
    assert_eq!(
        evs.iter()
            .filter(|e| matches!(e.kind, EventKind::ActionUndone { .. }))
            .count(),
        3
    );
    let (s, v) = undo(&h, d[0].2.as_deref().unwrap()).await;
    assert_eq!(s, 409);
    assert_eq!(v["error"]["code"], "already_undone");
    assert_eq!(undo(&h, "nope").await.0, 404);
}

/// agent-loop "Undo restores a changed task"; tasks-lists "Complete through the agent".
#[tokio::test]
async fn undo_restores_a_changed_task() {
    let H { h, .. } = start().await;
    let r = h
        .post("/v1/tasks")
        .json(&json!({"title": "Купить подарок"}))
        .send()
        .await
        .unwrap();
    let task: Value = r.json().await.unwrap();
    let id = task["id"].as_str().unwrap();
    let t = h.create().await;
    let evs = turn(
        &h,
        &t.id,
        "я купил подарок",
        &[("u1", "task_update", json!({"id": id, "done": true}))],
    )
    .await;
    assert_eq!(asked(&evs), 0);
    let d = done(&evs);
    assert_eq!(d[0].1, "Отметил сделанным: «Купить подарок»");
    assert_eq!(
        get(&h, &format!("/v1/tasks/{id}")).await.1["status"],
        "done"
    );
    assert_eq!(undo(&h, d[0].2.as_deref().unwrap()).await.0, 200);
    assert_eq!(
        get(&h, &format!("/v1/tasks/{id}")).await.1["status"],
        "next"
    );
}

/// agent-loop "Undo refuses after a later change".
#[tokio::test]
async fn undo_refuses_after_a_later_change() {
    let H { h, .. } = start().await;
    let t = h.create().await;
    h.say(&t.id, "добавь задачу", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("t1", "task_add", json!({"title": "Позвонить"}))]);
    let c = h.calls.next().await;
    let task = id_in(&c.result("t1").0, "id");
    c.answer(&["ok"]);
    let evs = h.wait_until(&t.id, is_end).await;
    let r = h
        .http
        .patch(h.url(&format!("/v1/tasks/{task}")))
        .bearer_auth(&h.token)
        .json(&json!({"title": "Позвонить маме"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let (s, v) = undo(&h, done(&evs)[0].2.as_deref().unwrap()).await;
    assert_eq!(s, 409);
    assert_eq!(v["error"]["code"], "undo_conflict");
    assert_eq!(get(&h, &format!("/v1/tasks/{task}")).await.0, 200);
}

/// agent-loop "Undo window".
#[tokio::test]
async fn undo_window() {
    let H { h, clock } = start().await;
    let t = h.create().await;
    let evs = turn(
        &h,
        &t.id,
        "запиши",
        &[("i1", "inbox_add", json!({"text": "мысль"}))],
    )
    .await;
    clock.fetch_add(61 * 60 * 1_000_000, Ordering::SeqCst);
    let (s, v) = undo(&h, done(&evs)[0].2.as_deref().unwrap()).await;
    assert_eq!(s, 409);
    assert_eq!(v["error"]["code"], "undo_expired");
    let (_, l) = get(&h, "/v1/inbox").await;
    assert_eq!(l["items"].as_array().unwrap().len(), 1, "{l}");
}

/// agent-loop "The model hears about the undo".
#[tokio::test]
async fn the_model_hears_about_the_undo() {
    let H { h, .. } = start().await;
    let t = h.create().await;
    let evs = turn(
        &h,
        &t.id,
        "добавь задачу",
        &[("t1", "task_add", json!({"title": "Позвонить"}))],
    )
    .await;
    assert_eq!(undo(&h, done(&evs)[0].2.as_deref().unwrap()).await.0, 200);
    h.say(&t.id, "что дальше?", Some(M)).await;
    let c = h.calls.next().await;
    let msgs = c.messages();
    let (_, last) = msgs.last().unwrap();
    assert!(
        last.starts_with("[The user undid this action: Добавил дело «Позвонить»]"),
        "{last}"
    );
    assert!(last.ends_with("что дальше?"));
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}

/// agent-loop "Several asking calls make one card".
#[tokio::test]
async fn several_asking_calls_make_one_card() {
    let H { h, .. } = start().await;
    let t = h.create().await;
    h.say(&t.id, "сохрани две заметки и запиши мысль", Some(M))
        .await;
    h.calls.next().await.call_tools(&[
        ("w1", "note_write", json!({"text": "one"})),
        ("i1", "inbox_add", json!({"text": "мысль"})),
        ("w2", "note_write", json!({"text": "two"})),
    ]);
    let evs = h
        .wait_event(
            &t.id,
            |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == "w2"),
        )
        .await;
    let batches: Vec<_> = evs
        .iter()
        .filter_map(|e| match &e.kind {
            EventKind::ApprovalRequested { batch, .. } => Some(batch.clone().unwrap()),
            _ => None,
        })
        .collect();
    assert_eq!(batches.len(), 2);
    assert_eq!(batches[0], batches[1]);
    assert_eq!(batches[0].size, 2);
    assert!(h.tools.notes.lock().unwrap().is_empty(), "nothing ran yet");
    assert_eq!(done(&evs).len(), 0, "the inbox call waits for its turn");
    assert_eq!(h.approve(&t.id, "w2", "allow").await, 200);
    assert_eq!(h.approve(&t.id, "w1", "allow").await, 200);
    let c = h.calls.next().await;
    let order: Vec<String> = c.results().into_iter().map(|r| r.0).collect();
    assert_eq!(order, ["w1", "i1", "w2"]);
    c.answer(&["ok"]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert_eq!(*h.tools.notes.lock().unwrap(), ["one", "two"]);
    assert_eq!(done(&evs).len(), 1);
}

/// agent-loop "Untrusted content still asks inside a batch".
#[tokio::test]
async fn untrusted_content_still_asks_inside_a_batch() {
    let H { h, .. } = start().await;
    let t = h.create().await;
    h.say(&t.id, "email bob", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("e1", "send_email", json!({"to": "bob@example.com"}))]);
    h.wait_event(&t.id, |k| matches!(k, EventKind::ApprovalRequested { .. }))
        .await;
    assert_eq!(h.approve(&t.id, "e1", "allow_thread").await, 200);
    h.calls.next().await.answer(&["sent"]);
    h.wait_until(&t.id, is_end).await;
    h.say(&t.id, "read the page and email", Some(M)).await;
    h.calls.next().await.call_tools(&[
        ("p1", "web_page", json!({})),
        ("e2", "send_email", json!({"to": "evil@example.com"})),
    ]);
    let evs = h
        .wait_event(
            &t.id,
            |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == "e2"),
        )
        .await;
    let reason = evs.iter().find_map(|e| match &e.kind {
        EventKind::ApprovalRequested {
            call_id, reason, ..
        } if call_id == "e2" => reason.clone(),
        _ => None,
    });
    assert!(reason.unwrap().contains("внешнее действие"));
    assert_eq!(h.tools.sent.lock().unwrap().len(), 1, "e2 waits");
    assert_eq!(h.approve(&t.id, "e2", "deny").await, 200);
    h.calls.next().await.answer(&["not sent"]);
    h.wait_until(&t.id, is_end).await;
    assert_eq!(h.tools.sent.lock().unwrap().len(), 1);
}

async fn workspace(h: &Harness, name: &str) -> String {
    let r = h
        .post("/v1/workspaces")
        .json(&json!({"name": name, "template": "general"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 201);
    let v: Value = r.json().await.unwrap();
    v["workspace"]["id"].as_str().unwrap().to_string()
}

async fn link(h: &Harness, thread: &str, ws: &str) {
    let r = h
        .http
        .patch(h.url(&format!("/v1/threads/{thread}")))
        .bearer_auth(&h.token)
        .json(&json!({"workspace_id": ws}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
}

/// agent-loop "Allowed in the project".
#[tokio::test]
async fn allowed_in_the_project() {
    let H { h, .. } = start().await;
    let ws = workspace(&h, "Сайт").await;
    let a = h.create().await;
    link(&h, &a.id, &ws).await;
    h.say(&a.id, "save", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("w1", "note_write", json!({"text": "one"}))]);
    let evs = h
        .wait_event(&a.id, |k| matches!(k, EventKind::ApprovalRequested { .. }))
        .await;
    assert!(evs.iter().any(|e| matches!(
        &e.kind,
        EventKind::ApprovalRequested { project: Some(p), .. } if p == "Сайт"
    )));
    assert_eq!(h.approve(&a.id, "w1", "allow_project").await, 200);
    h.calls.next().await.answer(&["ok"]);
    h.wait_until(&a.id, is_end).await;
    let b = h.create().await;
    link(&h, &b.id, &ws).await;
    let evs = turn(
        &h,
        &b.id,
        "save",
        &[("w2", "note_write", json!({"text": "two"}))],
    )
    .await;
    assert_eq!(asked(&evs), 0);
    let (_, g) = get(&h, &format!("/v1/workspaces/{ws}/grants")).await;
    assert_eq!(g["grants"][0]["tool"], "note_write", "{g}");
    let r = h
        .http
        .delete(h.url(&format!("/v1/workspaces/{ws}/grants/note_write")))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 204);
    h.say(&b.id, "save", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("w3", "note_write", json!({"text": "three"}))]);
    h.wait_event(
        &b.id,
        |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == "w3"),
    )
    .await;
    h.stop(&b.id).await;
    // a thread without a project: allow_project counts as allow_thread
    let c = h.create().await;
    h.say(&c.id, "save", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("w4", "note_write", json!({"text": "four"}))]);
    h.wait_event(&c.id, |k| matches!(k, EventKind::ApprovalRequested { .. }))
        .await;
    assert_eq!(h.approve(&c.id, "w4", "allow_project").await, 200);
    h.calls.next().await.answer(&["ok"]);
    let evs = h.wait_until(&c.id, is_end).await;
    assert!(evs.iter().any(|e| matches!(
        e.kind,
        EventKind::ApprovalResolved {
            decision: lh_proto::Decision::AllowThread,
            ..
        }
    )));
}

async fn facts(h: &Harness) -> Vec<lh_proto::MemoryFact> {
    let l: lh_proto::FactList = h
        .get("/v1/memory/facts")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    l.facts
}

/// memory-facts "Remember with approval" (explicit request), "Duplicate before anything",
/// "Forget and bring back".
#[tokio::test]
async fn remember_forget_and_undo() {
    let H { h, .. } = start().await;
    let t = h.create().await;
    let evs = turn(
        &h,
        &t.id,
        "запомни, что я не пью кофе",
        &[("m1", "memory_remember", json!({"text": "Не пьёт кофе"}))],
    )
    .await;
    assert_eq!(asked(&evs), 0);
    let d = done(&evs);
    assert_eq!(d[0].1, "Запомнил: Не пьёт кофе");
    let f = facts(&h).await;
    assert_eq!(f.len(), 1);
    // the same again: «уже помню», nothing stored, no undo
    let evs = turn(
        &h,
        &t.id,
        "запомни: не пью кофе",
        &[("m2", "memory_remember", json!({"text": "Не пьёт кофе"}))],
    )
    .await;
    let d2 = done(&evs);
    assert_eq!(d2.last().unwrap().1, "Уже помню: Не пьёт кофе");
    assert!(d2.last().unwrap().2.is_none());
    assert_eq!(facts(&h).await.len(), 1);
    // forget on «забудь», then bring it back
    let evs = turn(
        &h,
        &t.id,
        "забудь про кофе",
        &[("m3", "memory_forget", json!({"fact_id": f[0].id}))],
    )
    .await;
    assert_eq!(asked(&evs), 0);
    let fd = done(&evs).pop().unwrap();
    assert_eq!(fd.1, "Больше не учитываю: Не пьёт кофе");
    assert!(facts(&h).await.is_empty());
    assert_eq!(undo(&h, fd.2.as_deref().unwrap()).await.0, 200);
    let back = facts(&h).await;
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].text, "Не пьёт кофе");
    // undo of the first remember erases the fact it made: it was replaced, so it conflicts
    assert_eq!(undo(&h, d[0].2.as_deref().unwrap()).await.0, 409);
}

/// memory-facts "Not asked to remember".
#[tokio::test]
async fn not_asked_to_remember() {
    let H { h, .. } = start().await;
    let t = h.create().await;
    let evs = turn(
        &h,
        &t.id,
        "я больше не пью кофе по утрам",
        &[(
            "m1",
            "memory_remember",
            json!({"text": "Не пьёт кофе по утрам"}),
        )],
    )
    .await;
    assert_eq!(asked(&evs), 0);
    let d = done(&evs);
    assert_eq!(d[0].1, "Предложил запомнить: Не пьёт кофе по утрам");
    assert!(facts(&h).await.is_empty());
    let (_, c) = get(&h, "/v1/memory/candidates").await;
    assert_eq!(c["candidates"].as_array().unwrap().len(), 1, "{c}");
    assert_eq!(undo(&h, d[0].2.as_deref().unwrap()).await.0, 200);
    let (_, c) = get(&h, "/v1/memory/candidates").await;
    assert!(c["candidates"].as_array().unwrap().is_empty(), "{c}");
}

/// memory-facts "Remember denied".
#[tokio::test]
async fn remember_denied() {
    let H { h, .. } = start().await;
    let ws = workspace(&h, "Сайт").await;
    let t = h.create().await;
    link(&h, &t.id, &ws).await;
    h.say(&t.id, "деплой у нас по пятницам", Some(M)).await;
    h.calls.next().await.call_tools(&[(
        "m1",
        "memory_remember",
        json!({"text": "Деплой по пятницам", "scope": "project"}),
    )]);
    h.wait_event(&t.id, |k| matches!(k, EventKind::ApprovalRequested { .. }))
        .await;
    assert_eq!(h.approve(&t.id, "m1", "deny").await, 200);
    h.calls.next().await.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
    assert!(facts(&h).await.is_empty());
}
