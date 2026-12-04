//! project-rm-memory scenarios: removing a project keeps its memory unless asked; with
//! `forget_memory` every fact of the project scope is erased (every version), other facts and
//! the folder's `.lh/memory/` stay.

use crate::common;

use std::path::Path;

use lh_proto::workspaces::{CreatedWorkspace, WorkspaceRemoved};
use lh_proto::{FactList, MemoryFact};
use serde_json::{Value, json};

use common::Harness;

/// A daemon whose projects live in its temp home (never ~/Projects).
async fn start() -> Harness {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let home = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(home.join("config")).unwrap();
    std::fs::write(
        home.join("config/settings.yaml"),
        format!(
            "memory:\n  engine: sqlite\n  extract: false\ndefault_model: fake/m\nprojects:\n  root: \"{}\"\n",
            home.join("Projects").display()
        ),
    )
    .unwrap();
    let (model, calls) = common::fake_model();
    common::start_opts(dir, common::test_tools, model, calls, |o| o).await
}

async fn ok<T: serde::de::DeserializeOwned>(r: reqwest::Response) -> T {
    let s = r.status();
    let t = r.text().await.unwrap();
    assert!(s.is_success(), "{s}: {t}");
    serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {t}"))
}

async fn send(h: &Harness, method: reqwest::Method, path: &str, body: Value) -> reqwest::Response {
    h.http
        .request(method, h.url(path))
        .bearer_auth(&h.token)
        .json(&body)
        .send()
        .await
        .unwrap()
}

async fn fact(h: &Harness, text: &str, scope: Option<&str>) -> MemoryFact {
    let mut b = json!({ "text": text });
    if let Some(s) = scope {
        b["scope"] = json!(s);
    }
    ok(send(h, reqwest::Method::POST, "/v1/memory/facts", b).await).await
}

async fn texts(h: &Harness) -> Vec<String> {
    let l: FactList = ok(h.get("/v1/memory/facts").send().await.unwrap()).await;
    let mut v: Vec<String> = l.facts.into_iter().map(|f| f.text).collect();
    v.sort();
    v
}

async fn project(h: &Harness, name: &str) -> lh_proto::workspaces::Workspace {
    let c: CreatedWorkspace = ok(send(
        h,
        reqwest::Method::POST,
        "/v1/workspaces",
        json!({"name": name, "template": "general"}),
    )
    .await)
    .await;
    c.workspace
}

/// project-rm-memory "Remove keeps the memory by default".
#[tokio::test]
async fn remove_keeps_the_memory_by_default() {
    let h = start().await;
    let w = project(&h, "Сайт").await;
    fact(&h, "Деплой по пятницам", Some(&w.memory_scope)).await;
    let before = texts(&h).await;
    let r: WorkspaceRemoved = ok(send(
        &h,
        reqwest::Method::DELETE,
        &format!("/v1/workspaces/{}", w.id),
        json!({}),
    )
    .await)
    .await;
    assert_eq!((r.id.as_str(), r.forgotten_facts), (w.id.as_str(), 0));
    assert_eq!(texts(&h).await, before);
}

/// project-rm-memory "Remove with forget_memory erases the project's facts".
#[tokio::test]
async fn remove_with_forget_memory_erases_the_projects_facts() {
    let h = start().await;
    let w = project(&h, "Сайт").await;
    let other = project(&h, "Другой").await;
    let seeded = texts(&h).await.len();
    let f = fact(&h, "Деплой по пятницам", Some(&w.memory_scope)).await;
    let edited: MemoryFact = ok(send(
        &h,
        reqwest::Method::PATCH,
        &format!("/v1/memory/facts/{}", f.id),
        json!({"text": "Деплой по четвергам"}),
    )
    .await)
    .await;
    fact(&h, "Пишу по-русски", None).await;
    fact(&h, "Тесты через pytest", Some(&other.memory_scope)).await;
    ok::<Value>(
        send(
            &h,
            reqwest::Method::POST,
            &format!("/v1/workspaces/{}/memory/export", w.id),
            json!({}),
        )
        .await,
    )
    .await;
    let exported = Path::new(&w.path).join(".lh/memory/facts.jsonl");
    let before_files = std::fs::read_to_string(&exported).unwrap();
    let in_scope: FactList = ok(h
        .get(&format!("/v1/memory/facts?scope={}", w.memory_scope))
        .send()
        .await
        .unwrap())
    .await;
    let bad = send(
        &h,
        reqwest::Method::DELETE,
        &format!("/v1/workspaces/{}?forget_memory=maybe", w.id),
        json!({}),
    )
    .await;
    assert_eq!(bad.status(), 400);
    let r: WorkspaceRemoved = ok(send(
        &h,
        reqwest::Method::DELETE,
        &format!("/v1/workspaces/{}?forget_memory=true", w.id),
        json!({}),
    )
    .await)
    .await;
    // one per chain: template seed facts (if any) and the edited one
    assert_eq!(r.forgotten_facts, in_scope.facts.len(), "{r:?}");
    let left = texts(&h).await;
    assert!(left.contains(&"Пишу по-русски".to_string()), "{left:?}");
    assert!(left.contains(&"Тесты через pytest".to_string()), "{left:?}");
    assert!(!left.iter().any(|t| t.contains("Деплой")), "{left:?}");
    assert_eq!(
        left.len(),
        seeded + 2 + 1 - in_scope.facts.len(),
        "{left:?}"
    );
    for id in [&f.id, &edited.id] {
        let s = h
            .get(&format!("/v1/memory/facts/{id}"))
            .send()
            .await
            .unwrap()
            .status();
        assert_eq!(s, 404, "every version is erased");
    }
    // the folder is the user's: its export stays as it was
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(std::fs::read_to_string(&exported).unwrap(), before_files);
}
