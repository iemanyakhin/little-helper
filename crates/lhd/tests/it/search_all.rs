//! Scenarios of change unified-command-search over HTTP: `GET /v1/search/all` finds people by
//! first name, facts, conversations and tasks by word starts, and never by scattered letters.

use crate::common;

use lh_proto::search::SearchAll;
use serde_json::{Value, json};

use common::Harness;

const SETTINGS: &str = "memory:\n  engine: sqlite\n  extract: false\ndefault_model: fake/m\nmodules:\n  productivity:\n    enabled: true\n";

async fn start() -> Harness {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::fs::write(home.path().join("config/settings.yaml"), SETTINGS).unwrap();
    common::start_in(home).await
}

async fn post(h: &Harness, path: &str, body: Value) {
    let r = h.post(path).json(&body).send().await.unwrap();
    let s = r.status();
    assert!(s.is_success(), "{path}: {s}: {}", r.text().await.unwrap());
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

async fn search(h: &Harness, q: &str) -> SearchAll {
    let r = h
        .get(&format!("/v1/search/all?q={}", enc(q)))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    r.json().await.unwrap()
}

fn titles(r: &SearchAll, group: &str) -> Vec<String> {
    r.groups
        .iter()
        .find(|g| g.id == group)
        .map(|g| g.items.iter().map(|i| i.title.clone()).collect())
        .unwrap_or_default()
}

async fn seed(h: &Harness) {
    post(h, "/v1/people", json!({"name": "Иван Петров"})).await;
    post(h, "/v1/people", json!({"name": "Анна Смирнова"})).await;
    post(
        h,
        "/v1/memory/facts",
        json!({"text": "Отчёты пишу по ГОСТ"}),
    )
    .await;
    post(
        h,
        "/v1/tasks",
        json!({"title": "Позвонить Ивану про договор"}),
    )
    .await;
    // the first message titles the conversation
    let t = h.create().await;
    h.say(&t.id, "Подготовка отчёта Q4", Some("fake/m")).await;
    h.calls.next().await.answer(&["ок"]);
    h.wait_until(&t.id, common::is_end).await;
}

/// unified-command-search "First name finds the person".
#[tokio::test]
async fn first_name_finds_the_person_and_related_things() {
    let h = start().await;
    seed(&h).await;
    let r = search(&h, "Иван").await;
    assert_eq!(titles(&r, "people"), ["Иван Петров"], "{r:#?}");
    assert_eq!(
        titles(&r, "tasks"),
        ["Позвонить Ивану про договор"],
        "{r:#?}"
    );
    assert!(titles(&r, "facts").is_empty(), "{r:#?}");
    assert_eq!(r.groups[0].id, "people", "people come first");
    // facts and conversations by word starts, ё = е
    let r = search(&h, "отчет").await;
    assert_eq!(titles(&r, "facts"), ["Отчёты пишу по ГОСТ"], "{r:#?}");
    assert_eq!(titles(&r, "threads"), ["Подготовка отчёта Q4"], "{r:#?}");
}

/// unified-command-search "No misleading fuzzy matches".
#[tokio::test]
async fn scattered_letters_find_nothing() {
    let h = start().await;
    seed(&h).await;
    for q in ["Ивн", "ван", "трв"] {
        let r = search(&h, q).await;
        assert!(r.groups.is_empty(), "{q}: {r:#?}");
    }
    let r = h.get("/v1/search/all?q=%20").send().await.unwrap();
    assert_eq!(r.status(), 400);
}
