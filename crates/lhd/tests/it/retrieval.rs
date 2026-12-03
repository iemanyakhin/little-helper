//! add-memory-retrieval scenarios in the daemon (spec: memory-retrieval): the memory block of
//! model calls, the `memory_context` event, the `memory_search` tool and index maintenance.
//! The fake model records every request; everything lives under a temp home.

use crate::common;

use common::Harness;
use lh_memory::context::{HEADER, estimate_tokens};
use lh_proto::{EventKind, MemoryFact, Reindexed};
use serde_json::{Value, json};

const CLOUD: &str = "chatgpt/gpt-6-luna";
const LOCAL: &str = "local/model";

async fn add_fact(h: &Harness, body: Value) -> MemoryFact {
    let r = h.post("/v1/memory/facts").json(&body).send().await.unwrap();
    assert_eq!(r.status(), 201, "{}", r.text().await.unwrap_or_default());
    r.json().await.unwrap()
}

/// The memory block of a request's system prompt ("" when absent).
fn block(c: &common::Call) -> String {
    let s = c.req.system.clone().unwrap_or_default();
    s.find(HEADER)
        .map(|i| s[i..].to_string())
        .unwrap_or_default()
}

/// Everything the model was sent, as text.
fn request_text(c: &common::Call) -> String {
    let mut s = c.req.system.clone().unwrap_or_default();
    for (_, t) in c.messages() {
        s.push_str(&t);
        s.push('\n');
    }
    s
}

fn memory_contexts(evs: &[lh_proto::ThreadEvent]) -> Vec<Vec<String>> {
    evs.iter()
        .filter_map(|e| match &e.kind {
            EventKind::MemoryContext { fact_ids, .. } => Some(fact_ids.clone()),
            _ => None,
        })
        .collect()
}

// --- Context for each model call ----------------------------------------------------------------

#[tokio::test]
async fn budget_respected() {
    // 502 facts written straight to the store before the daemon starts (the index is then
    // built in one commit at start; 502 single writes would spend most of the test in fsync).
    let home = tempfile::tempdir().unwrap();
    let graph = lhd::memory::open_graph(
        &home.path().join("data"),
        lhd::settings::MemoryEngine::default(),
    )
    .unwrap();
    let now = "2026-01-01T00:00:00.000000Z";
    let pin = |text: &str| {
        let mut f = lh_memory::NewFact::manual(text, lh_memory::Kind::Rule);
        f.pinned = true;
        graph.add(f, now).unwrap()
    };
    let p1 = pin("Отвечать по-русски");
    let p2 = pin("Зовут Игорь");
    for i in 0..500 {
        graph
            .add(
                lh_memory::NewFact::manual(
                    &format!("Отчёт номер {i} оформлен по ГОСТ"),
                    lh_memory::Kind::Fact,
                ),
                now,
            )
            .unwrap();
    }
    drop(graph);
    let h = common::start_in(home).await;
    let t = h.create().await;
    h.say(&t.id, "как оформить отчёт по ГОСТ", Some(CLOUD))
        .await;
    let c = h.calls.next().await;
    let b = block(&c);
    assert!(
        estimate_tokens(&b) <= 1500,
        "block has {} tokens",
        estimate_tokens(&b)
    );
    assert!(
        b.contains(&format!("[fact:{}] Отвечать по-русски", p1.id)),
        "{b}"
    );
    assert!(b.contains(&format!("[fact:{}] Зовут Игорь", p2.id)), "{b}");
    let lines = b.lines().filter(|l| l.starts_with("- [fact:")).count();
    assert!(lines > 10 && lines < 102, "{lines} facts in the block");
    c.answer(&["ok"]);
    h.wait_until(&t.id, common::is_end).await;
}

#[tokio::test]
async fn private_fact_and_cloud_model() {
    let h = common::start().await;
    let secret = add_fact(
        &h,
        json!({"text": "Принимает метформин по утрам", "private": true}),
    )
    .await;
    let open = add_fact(&h, json!({"text": "Принимает витамин D зимой"})).await;
    let t = h.create().await;
    h.say(&t.id, "какие таблетки я принимаю?", Some(CLOUD))
        .await;
    let c = h.calls.next().await;
    let sent = request_text(&c);
    assert!(!sent.contains("метформин"), "{sent}");
    assert!(sent.contains(&open.id), "the open fact is relevant: {sent}");
    // the search tool hides it from the cloud model as well
    c.call_tools(&[(
        "s1",
        "memory_search",
        json!({"query": "метформин таблетки", "include_history": true}),
    )]);
    let c2 = h.calls.next().await;
    let (content, is_error) = c2.result("s1");
    assert!(!is_error, "{content}");
    assert!(!content.contains("метформин"), "{content}");
    assert!(!request_text(&c2).contains("метформин"));
    c2.answer(&["Витамин D."]);
    h.wait_until(&t.id, common::is_end).await;
    let evs = h.events(&t.id).await;
    assert!(!memory_contexts(&evs).concat().contains(&secret.id));

    // a local model may see it
    let t2 = h.create().await;
    h.say(&t2.id, "какие таблетки я принимаю?", Some(LOCAL))
        .await;
    let c = h.calls.next().await;
    assert!(request_text(&c).contains("метформин"));
    c.answer(&["ok"]);
    h.wait_until(&t2.id, common::is_end).await;
}

// --- Transparency event ---------------------------------------------------------------------

#[tokio::test]
async fn facts_used_are_recorded() {
    let h = common::start().await;
    let a = add_fact(
        &h,
        json!({"text": "Олег — юрист компании", "entities": ["Олег"]}),
    )
    .await;
    let b = add_fact(
        &h,
        json!({"text": "С Олегом говорить после обеда", "entities": ["Олег"]}),
    )
    .await;
    add_fact(&h, json!({"text": "Любит зелёный чай"})).await;
    let t = h.create().await;
    h.say(&t.id, "позвонить Олегу насчёт договора", Some(CLOUD))
        .await;
    let c = h.calls.next().await;
    let blk = block(&c);
    let sent: Vec<&str> = blk
        .lines()
        .filter_map(|l| l.strip_prefix("- [fact:"))
        .filter_map(|l| l.split(']').next())
        .collect();
    let mut want = vec![a.id.as_str(), b.id.as_str()];
    let mut got = sent.clone();
    want.sort();
    got.sort();
    assert_eq!(got, want, "{blk}");
    // a tool step with the same facts journals no second event
    c.call_tools(&[("t1", "time_now", json!({}))]);
    let c2 = h.calls.next().await;
    c2.answer(&["Позвоню."]);
    h.wait_until(&t.id, common::is_end).await;
    let evs = h.events(&t.id).await;
    let ctx = memory_contexts(&evs);
    assert_eq!(ctx.len(), 1, "{:?}", common::types(&evs));
    assert_eq!(ctx[0], sent);
    // journaled before the model call it describes, within the turn
    let types = common::types(&evs);
    let i = types.iter().position(|t| *t == "memory_context").unwrap();
    assert_eq!(types[i - 1], "turn_started", "{types:?}");
}

#[tokio::test]
async fn no_facts_no_event() {
    let h = common::start().await;
    let t = h.create().await;
    h.say(&t.id, "привет", Some(CLOUD)).await;
    let c = h.calls.next().await;
    assert!(block(&c).is_empty());
    c.answer(&["Привет!"]);
    h.wait_until(&t.id, common::is_end).await;
    assert!(memory_contexts(&h.events(&t.id).await).is_empty());
}

// --- Search tool ----------------------------------------------------------------------------

#[tokio::test]
async fn history_lookup() {
    let h = common::start().await;
    let old = add_fact(&h, json!({"text": "Живу в Москве", "entities": ["город"]})).await;
    let r = h
        .http
        .patch(h.url(&format!("/v1/memory/facts/{}", old.id)))
        .bearer_auth(&h.token)
        .json(&json!({"text": "Живу в Казани"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let new: MemoryFact = r.json().await.unwrap();
    let t = h.create().await;
    h.say(&t.id, "где я жил раньше?", Some(CLOUD)).await;
    let c = h.calls.next().await;
    assert!(c.req.tools.iter().any(|s| s.name == "memory_search"));
    c.call_tools(&[(
        "s1",
        "memory_search",
        json!({"query": "где я жил раньше", "include_history": true}),
    )]);
    // risk `read`: no approval
    let c2 = h.calls.next().await;
    let (content, is_error) = c2.result("s1");
    assert!(!is_error, "{content}");
    let v: Value = serde_json::from_str(&content).unwrap();
    let facts = v["facts"].as_array().unwrap();
    let past = facts
        .iter()
        .find(|f| f["id"] == old.id.as_str())
        .unwrap_or_else(|| panic!("superseded fact missing: {content}"));
    assert_eq!(past["current"], false);
    assert_eq!(past["valid_from"], old.valid_from.as_str());
    assert!(past["valid_to"].is_string(), "{past}");
    assert_eq!(past["kind"], "fact");
    assert_eq!(past["source"]["type"], "manual");
    let cur = facts.iter().find(|f| f["id"] == new.id.as_str()).unwrap();
    assert_eq!(cur["current"], true);
    assert!(cur["valid_to"].is_null());
    c2.answer(&["Раньше вы жили в Москве."]);
    h.wait_until(&t.id, common::is_end).await;
    let evs = h.events(&t.id).await;
    assert!(
        !evs.iter()
            .any(|e| e.kind.type_name() == "approval_requested")
    );
}

// --- Index maintenance ----------------------------------------------------------------------

fn open_daemon(home: &std::path::Path) -> lhd::Daemon {
    let (model, _) = common::fake_model();
    lhd::Daemon::open(lhd::Options::new(
        home.join("data"),
        home.join("config"),
        model,
    ))
    .unwrap()
}

#[tokio::test]
async fn missing_index_rebuilt() {
    let home = tempfile::tempdir().unwrap();
    let d = open_daemon(home.path());
    let f = d
        .threads()
        .memory()
        .add(lh_memory::NewFact::manual(
            "Пишу отчёты по ГОСТ",
            lh_memory::Kind::Rule,
        ))
        .await
        .unwrap();
    drop(d);
    let index = home.path().join("cache").join(lhd::memory::INDEX_DIR);
    assert!(index.is_dir(), "the index lives in the cache directory");
    std::fs::remove_dir_all(&index).unwrap();
    let d = open_daemon(home.path());
    assert!(index.is_dir(), "rebuilt at start");
    let found = d
        .threads()
        .memory()
        .search(
            "как оформить отчёт",
            lh_memory::search::SearchOptions {
                limit: 3,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].fact.id, f.id);
}

#[tokio::test]
async fn writes_reach_the_index_and_reindex() {
    let h = common::start().await;
    let f = add_fact(&h, json!({"text": "Любит велосипед"})).await;
    let search = |q: &'static str| {
        let h = &h;
        async move {
            let t = h.create().await;
            h.say(&t.id, q, Some(CLOUD)).await;
            let c = h.calls.next().await;
            let b = block(&c);
            c.answer(&["ok"]);
            h.wait_until(&t.id, common::is_end).await;
            b
        }
    };
    assert!(search("велосипеды").await.contains(&f.id));
    let r = h
        .post(&format!("/v1/memory/facts/{}/forget", f.id))
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    assert!(
        search("велосипеды").await.is_empty(),
        "forgotten facts leave the context"
    );
    let r = h
        .post("/v1/memory/reindex")
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let n: Reindexed = r.json().await.unwrap();
    assert_eq!(n.facts, 1, "history is indexed too");
}
