//! add-memory-facts scenarios over HTTP (specs: memory-graph-store, memory-facts,
//! memory-review): an in-process daemon with the scripted fake model, and the real `lhd` binary
//! for the store lock and SIGKILL durability. Everything lives under a temp home.

use crate::common;

use std::process::{Child, Command, Stdio};
use std::time::Duration;

use common::Harness;
use lh_proto::{
    CandidateList, EventKind, FactList, FactSource, MemoryCandidate, MemoryFact, ThreadEvent,
};
use serde_json::{Value, json};

const M: &str = "fake/model";
const EXTRACT: &str = "fake/extract";

// --- helpers ---------------------------------------------------------------------------------

async fn start_with_settings(settings: &str) -> Harness {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::fs::write(home.path().join("config/settings.yaml"), settings).unwrap();
    common::start_in(home).await
}

/// A daemon whose finished turns are sent to `fake/extract` for extraction.
async fn start_extracting() -> Harness {
    start_with_settings(&format!(
        "memory:\n  extract: true\n  extract_model: {EXTRACT}\n"
    ))
    .await
}

async fn add_fact(h: &Harness, body: Value) -> MemoryFact {
    let r = h.post("/v1/memory/facts").json(&body).send().await.unwrap();
    assert_eq!(r.status(), 201, "{}", r.text().await.unwrap_or_default());
    r.json().await.unwrap()
}

async fn facts(h: &Harness, query: &str) -> Vec<MemoryFact> {
    let r = h
        .get(&format!("/v1/memory/facts{query}"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap_or_default());
    r.json::<FactList>().await.unwrap().facts
}

async fn candidates(h: &Harness) -> Vec<MemoryCandidate> {
    h.get("/v1/memory/candidates")
        .send()
        .await
        .unwrap()
        .json::<CandidateList>()
        .await
        .unwrap()
        .candidates
}

/// Poll the review queue until it has `n` candidates.
async fn wait_candidates(h: &Harness, n: usize) -> Vec<MemoryCandidate> {
    for _ in 0..250 {
        let c = candidates(h).await;
        if c.len() >= n {
            return c;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("review queue never reached {n}: {:#?}", candidates(h).await);
}

/// The text of every message part of a model request.
fn request_text(c: &common::Call) -> String {
    let mut s = c.req.system.clone().unwrap_or_default();
    for (_, t) in c.messages() {
        s.push_str(&t);
        s.push('\n');
    }
    s
}

fn extraction_answer(c: &common::Call, candidates: Value) {
    c.answer(&[&json!({ "candidates": candidates }).to_string()]);
}

/// One turn: the user says `text`, the model answers `answer`; returns the user message seq.
async fn turn(h: &Harness, thread: &str, text: &str, answer: &str) -> u64 {
    let seq = h.say(thread, text, Some(M)).await;
    h.calls.next().await.answer(&[answer]);
    h.wait_until(thread, common::is_end).await;
    seq
}

// --- memory-facts ----------------------------------------------------------------------------

#[tokio::test]
async fn edit_keeps_history() {
    let h = common::start().await;
    let old = add_fact(&h, json!({"text": "Живу в Москве", "entities": ["город"]})).await;
    let r = h
        .http
        .patch(h.url(&format!("/v1/memory/facts/{}", old.id)))
        .bearer_auth(&h.token)
        .json(&json!({"text": "Живу в Санкт-Петербурге"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let new: MemoryFact = r.json().await.unwrap();
    assert_eq!(new.supersedes.as_deref(), Some(old.id.as_str()));
    assert_eq!(new.entities, ["город"], "absent fields are kept");
    let current = facts(&h, "").await;
    assert_eq!(current.len(), 1);
    assert_eq!(current[0].text, "Живу в Санкт-Петербурге");
    let hist: FactList = h
        .get(&format!("/v1/memory/facts/{}/history", new.id))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(hist.facts.len(), 2);
    let o = &hist.facts[0];
    assert_eq!(o.text, "Живу в Москве");
    assert_eq!(o.valid_from, old.valid_from);
    assert_eq!(o.valid_to.as_deref(), Some(new.valid_from.as_str()));
    // the old fact is still readable on its own, and in a list with history
    assert_eq!(facts(&h, "?history=true").await.len(), 2);
}

#[tokio::test]
async fn as_of_a_past_date() {
    let h = common::start().await;
    let old = add_fact(&h, json!({"text": "Живу в Москве"})).await;
    let new: MemoryFact = h
        .http
        .patch(h.url(&format!("/v1/memory/facts/{}", old.id)))
        .bearer_auth(&h.token)
        .json(&json!({"text": "Живу в Санкт-Петербурге"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    // a moment before the edit, written with an offset (any RFC 3339 instant is accepted)
    let before: jiff::Timestamp = old.valid_from.parse().unwrap();
    let q = before
        .to_zoned_datetime(jiff::tz::TimeZone::get("Europe/Moscow").unwrap())
        .strftime("%Y-%m-%dT%H:%M:%S%.6f%:z")
        .to_string()
        .replace('+', "%2B");
    let then = facts(&h, &format!("?as_of={q}")).await;
    assert_eq!(
        then.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(),
        [old.id.as_str()]
    );
    let now = facts(&h, &format!("?as_of={}", new.valid_from)).await;
    assert_eq!(now[0].id, new.id);
    let r = h
        .get("/v1/memory/facts?as_of=yesterday")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 400);
}

#[tokio::test]
async fn erase() {
    let h = common::start().await;
    let old = add_fact(&h, json!({"text": "Живу в Москве"})).await;
    let new: MemoryFact = h
        .http
        .patch(h.url(&format!("/v1/memory/facts/{}", old.id)))
        .bearer_auth(&h.token)
        .json(&json!({"text": "Живу в Казани"}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let r = h
        .post(&format!("/v1/memory/facts/{}/erase", new.id))
        .json(&json!({"confirm": true}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    for id in [&old.id, &new.id] {
        let r = h
            .get(&format!("/v1/memory/facts/{id}"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 404);
        let r = h
            .get(&format!("/v1/memory/facts/{id}/history"))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 404);
    }
    assert!(facts(&h, "?history=true").await.is_empty());
}

#[tokio::test]
async fn erase_needs_confirmation() {
    let h = common::start().await;
    let f = add_fact(&h, json!({"text": "Пишу отчёты по ГОСТ"})).await;
    for body in [json!({}), json!({"confirm": false})] {
        let r = h
            .post(&format!("/v1/memory/facts/{}/erase", f.id))
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 400);
        let e: lh_proto::ApiError = r.json().await.unwrap();
        assert_eq!(e.error.code, "invalid_request");
    }
    let r = h
        .post(&format!("/v1/memory/facts/{}/erase", f.id))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 400, "no body = no confirmation");
    assert_eq!(facts(&h, "").await.len(), 1, "the fact still exists");
}

#[tokio::test]
async fn forget_pin_private_and_filters() {
    let h = common::start().await;
    let a = add_fact(
        &h,
        json!({"text": "Любит зелёный чай", "kind": "preference"}),
    )
    .await;
    let b = add_fact(&h, json!({"text": "Работает в банке"})).await;
    assert_eq!(a.source, FactSource::Manual);
    let p: MemoryFact = h
        .post(&format!("/v1/memory/facts/{}/pin", a.id))
        .json(&json!({"pinned": true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(p.pinned);
    let p: MemoryFact = h
        .post(&format!("/v1/memory/facts/{}/private", a.id))
        .json(&json!({"private": true}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(p.private && p.pinned);
    assert_eq!(facts(&h, "?kind=preference").await.len(), 1);
    assert_eq!(facts(&h, "?text=%D0%A7%D0%90%D0%99").await.len(), 1); // "ЧАЙ"
    let r = h
        .post(&format!("/v1/memory/facts/{}/forget", b.id))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let r = h
        .post(&format!("/v1/memory/facts/{}/forget", b.id))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 409, "already forgotten");
    assert_eq!(facts(&h, "").await.len(), 1);
    assert_eq!(facts(&h, "?history=true").await.len(), 2, "history kept");
    let r = h.get("/v1/memory/facts?kind=mood").send().await.unwrap();
    assert_eq!(r.status(), 400);
}

#[tokio::test]
async fn remember_with_approval() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "Запомни, что я не пью кофе", Some(M)).await;
    let c1 = h.calls.next().await;
    assert!(c1.req.tools.iter().any(|s| s.name == "memory_remember"));
    c1.call_tools(&[(
        "r1",
        "memory_remember",
        json!({"text": "Не пьёт кофе", "kind": "preference", "entities": ["кофе"]}),
    )]);
    let evs = h
        .wait_event(&t.id, |k| k.type_name() == "approval_requested")
        .await;
    let card = evs
        .iter()
        .find_map(|e| match &e.kind {
            EventKind::ApprovalRequested { details, risk, .. } => Some((details.clone(), *risk)),
            _ => None,
        })
        .unwrap();
    assert_eq!(card.1, lh_proto::Risk::Write);
    assert!(
        card.0.as_deref().unwrap_or("").contains("Не пьёт кофе"),
        "the card shows the exact text: {card:?}"
    );
    let call_seq = evs
        .iter()
        .find(|e| matches!(&e.kind, EventKind::ToolCall { call_id, .. } if call_id == "r1"))
        .unwrap()
        .seq;
    assert_eq!(h.approve(&t.id, "r1", "allow").await, 200);
    let c2 = h.calls.next().await;
    let (content, is_error) = c2.result("r1");
    assert!(!is_error, "{content}");
    let v: Value = serde_json::from_str(&content).unwrap();
    let id = v["fact_id"].as_str().unwrap().to_string();
    c2.answer(&["Запомнил."]);
    h.wait_until(&t.id, common::is_end).await;
    let f: MemoryFact = h
        .get(&format!("/v1/memory/facts/{id}"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(f.text, "Не пьёт кофе");
    assert!(f.valid_to.is_none());
    assert_eq!(
        f.source,
        FactSource::Thread {
            thread_id: t.id.clone(),
            seq: call_seq
        }
    );
}

#[tokio::test]
async fn remember_denied() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "Запомни, что я не пью кофе", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("r1", "memory_remember", json!({"text": "Не пьёт кофе"}))]);
    h.wait_event(&t.id, |k| k.type_name() == "approval_requested")
        .await;
    assert_eq!(h.approve(&t.id, "r1", "deny").await, 200);
    let c2 = h.calls.next().await;
    assert!(c2.result("r1").1, "denied result is an error");
    c2.answer(&["Хорошо, не буду."]);
    h.wait_until(&t.id, common::is_end).await;
    assert!(
        facts(&h, "?history=true").await.is_empty(),
        "no fact stored"
    );
}

#[tokio::test]
async fn forget_tool_ends_validity() {
    let h = common::start().await;
    let f = add_fact(&h, json!({"text": "Работает в банке"})).await;
    let t = h.create().await;
    h.say(&t.id, "Забудь, где я работаю", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("f1", "memory_forget", json!({"fact_id": f.id}))]);
    let evs = h
        .wait_event(&t.id, |k| k.type_name() == "approval_requested")
        .await;
    assert!(evs.iter().any(|e| matches!(&e.kind,
        EventKind::ApprovalRequested { details: Some(d), .. } if d.contains("Работает в банке"))));
    h.approve(&t.id, "f1", "allow").await;
    let c2 = h.calls.next().await;
    assert!(!c2.result("f1").1);
    c2.answer(&["Забыл."]);
    h.wait_until(&t.id, common::is_end).await;
    assert!(facts(&h, "").await.is_empty());
    assert_eq!(facts(&h, "?history=true").await.len(), 1, "history kept");
}

#[tokio::test]
async fn private_not_sent_to_cloud() {
    let h = start_extracting().await;
    add_fact(
        &h,
        json!({"text": "Принимает антидепрессанты", "entities": ["Аня"], "private": true}),
    )
    .await;
    add_fact(&h, json!({"text": "Аня — сестра", "entities": ["Аня"]})).await;
    let t = h.create().await;
    turn(&h, &t.id, "Завтра еду к Ане", "Хорошей поездки!").await;
    let x = h.calls.next().await;
    assert_eq!(x.req.model, EXTRACT);
    let text = request_text(&x);
    assert!(
        text.contains("Аня — сестра"),
        "public facts are given: {text}"
    );
    assert!(
        !text.contains("антидепрессанты"),
        "a private fact went to a cloud model: {text}"
    );
    extraction_answer(&x, json!([]));
}

#[tokio::test]
async fn private_facts_reach_local_models() {
    let h = start_with_settings("memory:\n  extract_model: local/llm\n").await;
    add_fact(
        &h,
        json!({"text": "Принимает антидепрессанты", "entities": ["Аня"], "private": true}),
    )
    .await;
    let t = h.create().await;
    turn(&h, &t.id, "Завтра еду к Ане", "Хорошей поездки!").await;
    let x = h.calls.next().await;
    assert!(request_text(&x).contains("антидепрессанты"));
    extraction_answer(&x, json!([]));
}

// --- memory-review ---------------------------------------------------------------------------

#[tokio::test]
async fn candidate_from_a_conversation() {
    let h = start_extracting().await;
    let t = h.create().await;
    let seq = turn(&h, &t.id, "Я переехал в Казань", "Поздравляю с переездом!").await;
    let x = h.calls.next().await;
    assert!(x.req.response_schema.is_some(), "structured output");
    assert!(request_text(&x).contains("Я переехал в Казань"));
    extraction_answer(
        &x,
        json!([{"text": "Живёт в Казани", "kind": "fact", "entities": ["Казань"], "private": false, "replaces_fact_id": null}]),
    );
    let c = wait_candidates(&h, 1).await;
    assert_eq!(c[0].text, "Живёт в Казани");
    assert_eq!(c[0].kind, "fact");
    assert_eq!(
        c[0].source,
        FactSource::Thread {
            thread_id: t.id.clone(),
            seq
        }
    );
    assert!(facts(&h, "?history=true").await.is_empty(), "no fact yet");
}

#[tokio::test]
async fn extraction_disabled() {
    let h = start_with_settings(&format!(
        "default_model: {M}\nmemory:\n  extract: false\n  extract_model: {EXTRACT}\n"
    ))
    .await;
    let t = h.create().await;
    turn(&h, &t.id, "Я переехал в Казань", "Поздравляю!").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!h.calls.pending().await, "no extraction request");
    assert!(candidates(&h).await.is_empty());
}

#[tokio::test]
async fn extraction_failure_does_not_affect_the_turn() {
    let h = start_extracting().await;
    let t = h.create().await;
    turn(&h, &t.id, "Я переехал в Казань", "Поздравляю!").await;
    let x = h.calls.next().await;
    x.answer(&["not json"]);
    // the next turn runs normally
    turn(&h, &t.id, "Спасибо", "Пожалуйста").await;
    let evs: Vec<ThreadEvent> = h.events(&t.id).await;
    assert_eq!(
        evs.iter()
            .filter(|e| e.kind.type_name() == "turn_finished")
            .count(),
        2
    );
}

#[tokio::test]
async fn duplicate_dropped() {
    let h = start_extracting().await;
    add_fact(&h, json!({"text": "Не пью кофе", "kind": "preference"})).await;
    let t = h.create().await;
    turn(&h, &t.id, "Кофе я не пью, налей чаю", "Хорошо").await;
    let x = h.calls.next().await;
    extraction_answer(
        &x,
        json!([
            {"text": "Не пьёт кофе", "kind": "preference", "entities": ["кофе"], "private": false, "replaces_fact_id": null},
            {"text": "Любит чай", "kind": "preference", "entities": ["чай"], "private": false, "replaces_fact_id": null}
        ]),
    );
    let c = wait_candidates(&h, 1).await;
    assert_eq!(
        c.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(),
        ["Любит чай"]
    );
}

#[tokio::test]
async fn proposed_replacement() {
    let h = start_extracting().await;
    let moscow = add_fact(&h, json!({"text": "Живёт в Москве", "entities": ["город"]})).await;
    let t = h.create().await;
    turn(&h, &t.id, "Я теперь живу в Казани", "Понял").await;
    let x = h.calls.next().await;
    assert!(
        request_text(&x).contains(&moscow.id),
        "known facts are listed with ids"
    );
    extraction_answer(
        &x,
        json!([{"text": "Живёт в Казани", "kind": "fact", "entities": ["город"], "private": false, "replaces_fact_id": moscow.id}]),
    );
    let c = wait_candidates(&h, 1).await;
    assert_eq!(c[0].replaces.as_deref(), Some(moscow.id.as_str()));
    assert_eq!(c[0].replaces_text.as_deref(), Some("Живёт в Москве"));
    let r = h
        .post(&format!("/v1/memory/candidates/{}/accept", c[0].id))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let new: MemoryFact = r.json().await.unwrap();
    assert_eq!(new.supersedes.as_deref(), Some(moscow.id.as_str()));
    let cur = facts(&h, "").await;
    assert_eq!(cur.len(), 1);
    assert_eq!(cur[0].text, "Живёт в Казани");
    let old: MemoryFact = h
        .get(&format!("/v1/memory/facts/{}", moscow.id))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(old.valid_to.is_some());
}

#[tokio::test]
async fn health_detail() {
    let h = start_extracting().await;
    let t = h.create().await;
    turn(
        &h,
        &t.id,
        "Мне поставили диагноз диабет 2 типа",
        "Сочувствую",
    )
    .await;
    let x = h.calls.next().await;
    assert!(
        x.req.system.as_deref().unwrap_or("").contains("health"),
        "the extractor is told to mark health details private"
    );
    // even when the model forgets the flag, the candidate is private
    extraction_answer(
        &x,
        json!([{"text": "Диабет 2 типа", "kind": "fact", "entities": [], "private": false, "replaces_fact_id": null}]),
    );
    let c = wait_candidates(&h, 1).await;
    assert!(c[0].private, "{c:?}");
    let f: MemoryFact = h
        .post(&format!("/v1/memory/candidates/{}/accept", c[0].id))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(f.private, "the accepted fact stays private");
}

#[tokio::test]
async fn accept_with_edit() {
    let h = start_extracting().await;
    let t = h.create().await;
    turn(&h, &t.id, "Я переехал в Казань", "Поздравляю!").await;
    extraction_answer(
        &h.calls.next().await,
        json!([
            {"text": "Живёт в Казани", "kind": "fact", "entities": [], "private": false, "replaces_fact_id": null},
            {"text": "Переехал недавно", "kind": "other", "entities": [], "private": false, "replaces_fact_id": null}
        ]),
    );
    let c = wait_candidates(&h, 2).await;
    let r = h
        .post(&format!("/v1/memory/candidates/{}/accept", c[0].id))
        .json(&json!({"text": "Живёт в Казани с декабря 2026"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let r = h
        .post(&format!("/v1/memory/candidates/{}/reject", c[1].id))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let cur = facts(&h, "").await;
    assert_eq!(cur.len(), 1);
    assert_eq!(cur[0].text, "Живёт в Казани с декабря 2026");
    assert!(candidates(&h).await.is_empty(), "candidates are gone");
    let r = h
        .post(&format!("/v1/memory/candidates/{}/accept", c[0].id))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 404);
}

#[tokio::test]
async fn sqlite_engine_selectable() {
    let h = start_with_settings("memory:\n  engine: sqlite\n").await;
    add_fact(&h, json!({"text": "Пишу отчёты по ГОСТ"})).await;
    assert_eq!(facts(&h, "").await.len(), 1);
    assert!(h.data().join("memory/memory.db").exists());
    assert!(!h.data().join("memory/user.rl").exists());
}

// --- memory-graph-store: the real binary -----------------------------------------------------

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn lhd(home: &std::path::Path, port: u16) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_lhd"));
    c.env("LH_HOME", home)
        .env("LH_SECRET_STORE", "memory")
        .env("LH_LISTEN", format!("127.0.0.1:{port}"))
        .env("LH_LOG", "warn");
    c
}

struct Kill(Child);
impl Drop for Kill {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Wait for this daemon's own "lhd listening" log line (written once the server accepts
/// requests), up to 60 s on a loaded machine; panics when the daemon exits first. Unlike
/// polling `/v1/health`, another test's daemon on a reused port cannot answer for it.
async fn wait_listening(d: &mut Kill, log: &std::path::Path) {
    let start = std::time::Instant::now();
    loop {
        if std::fs::read_to_string(log).is_ok_and(|t| t.contains("lhd listening")) {
            return;
        }
        if let Some(status) = d.0.try_wait().unwrap() {
            panic!("lhd exited ({status}) before listening");
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "lhd did not start in 60 s"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[test]
fn store_locked() {
    let home = tempfile::tempdir().unwrap();
    let store = home.path().join("data/memory/user.rl");
    // another process holding the store: this test process, through the engine itself
    let _held = lh_memory_relate::RelateGraph::open(&store).unwrap();
    let out = lhd(home.path(), free_port())
        .stdout(Stdio::null())
        .output()
        .unwrap();
    assert!(!out.status.success(), "lhd must refuse to start");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains(&store.display().to_string()), "{err}");
    assert!(
        err.contains("locked") && err.contains("user.rl.lock"),
        "{err}"
    );
}

#[tokio::test]
async fn kill_after_write() {
    lh_models::init_tls();
    for engine in ["relate", "sqlite"] {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join("config")).unwrap();
        std::fs::write(
            home.path().join("config/settings.yaml"),
            format!("memory:\n  engine: {engine}\n"),
        )
        .unwrap();
        let port = free_port();
        let base = format!("http://127.0.0.1:{port}");
        let log1 = home.path().join("lhd-1.log");
        let mut d = Kill(
            lhd(home.path(), port)
                .arg("--log-file")
                .arg(&log1)
                .env("LH_LOG", "info")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
        wait_listening(&mut d, &log1).await;
        let token = std::fs::read_to_string(home.path().join("data/api-token")).unwrap();
        let http = reqwest::Client::new();
        let r = http
            .post(format!("{base}/v1/memory/facts"))
            .bearer_auth(&token)
            .json(&json!({"text": "Пишу отчёты по ГОСТ", "entities": ["ГОСТ"]}))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 201, "{engine}");
        let f: MemoryFact = r.json().await.unwrap();
        d.0.kill().unwrap(); // SIGKILL right after the acknowledgement
        d.0.wait().unwrap();

        let log2 = home.path().join("lhd-2.log");
        let mut d2 = Kill(
            lhd(home.path(), port)
                .arg("--log-file")
                .arg(&log2)
                .env("LH_LOG", "info")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap(),
        );
        wait_listening(&mut d2, &log2).await;
        let got: MemoryFact = http
            .get(format!("{base}/v1/memory/facts/{}", f.id))
            .bearer_auth(&token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(got.text, "Пишу отчёты по ГОСТ", "{engine}");
        assert!(got.valid_to.is_none(), "{engine}: still current");
        assert_eq!(got.entities, ["гост"], "{engine}");
    }
}
