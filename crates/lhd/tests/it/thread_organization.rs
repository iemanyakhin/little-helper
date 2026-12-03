//! thread-organization spec scenarios over HTTP (change add-chat-organization): rename, pin,
//! archive, move between projects, filters and search, soft delete with restore, list updates.

use crate::common;

use common::{Harness, is_end};
use lh_proto::workspaces::CreatedWorkspace;
use lh_proto::{Thread, ThreadDeleted, ThreadList, ThreadsChanged};
use serde_json::{Value, json};

const M: &str = "fake/m";

/// A daemon over a fresh home; `projects.root` is `<home>/Projects`.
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

async fn patch(h: &Harness, id: &str, body: Value) -> Thread {
    ok(send(
        h,
        reqwest::Method::PATCH,
        &format!("/v1/threads/{id}"),
        body,
    )
    .await)
    .await
}

async fn list(h: &Harness, query: &str) -> Vec<Thread> {
    ok::<ThreadList>(h.get(&format!("/v1/threads{query}")).send().await.unwrap())
        .await
        .threads
}

fn ids(l: &[Thread]) -> Vec<&str> {
    l.iter().map(|t| t.id.as_str()).collect()
}

async fn project(h: &Harness, name: &str) -> String {
    let r = send(
        h,
        reqwest::Method::POST,
        "/v1/workspaces",
        json!({"name": name, "template": "general"}),
    )
    .await;
    ok::<CreatedWorkspace>(r).await.workspace.id
}

#[tokio::test]
async fn rename_pin_and_archive() {
    let h = start().await;
    let a = h.create().await;
    let b = h.create().await;
    let c = h.create().await;
    // Rename
    let t = patch(&h, &a.id, json!({"title": "  Смета кухни  "})).await;
    assert_eq!(t.title.as_deref(), Some("Смета кухни"));
    let r = send(
        &h,
        reqwest::Method::PATCH,
        &format!("/v1/threads/{}", a.id),
        json!({"title": " "}),
    )
    .await;
    assert_eq!(r.status(), 400);
    // Pinned on top
    let t = patch(&h, &a.id, json!({"pinned": true})).await;
    assert!(t.pinned);
    assert_eq!(ids(&list(&h, "").await), [&a.id, &c.id, &b.id]);
    // Archive: out of the default list, in the archive, unpinned
    let t = patch(&h, &a.id, json!({"archived": true})).await;
    assert!(t.archived_at.is_some() && !t.pinned);
    assert_eq!(ids(&list(&h, "").await), [&c.id, &b.id]);
    assert_eq!(ids(&list(&h, "?archived=true").await), [&a.id]);
    // Back from the archive
    let t = patch(&h, &a.id, json!({"archived": false})).await;
    assert!(t.archived_at.is_none());
    assert_eq!(list(&h, "?archived=true").await.len(), 0);
}

#[tokio::test]
async fn writing_in_an_archived_thread_brings_it_back() {
    let h = start().await;
    let t = h.create().await;
    patch(&h, &t.id, json!({"archived": true})).await;
    h.say(&t.id, "ещё вопрос", Some(M)).await;
    h.calls.next().await.answer(&["ок"]);
    h.wait_until(&t.id, is_end).await;
    let t = h.thread(&t.id).await;
    assert!(t.archived_at.is_none());
    assert_eq!(t.last_model.as_deref(), Some(M));
}

#[tokio::test]
async fn move_between_projects_and_filter() {
    let h = start().await;
    let site = project(&h, "Сайт студии").await;
    let repair = project(&h, "Ремонт").await;
    let a = h.create().await;
    let b = h.create().await;
    let t = patch(&h, &a.id, json!({"workspace_id": site})).await;
    assert_eq!(t.workspace.as_deref(), Some("Сайт студии"));
    let t = patch(&h, &a.id, json!({"workspace_id": repair})).await;
    assert_eq!(t.workspace.as_deref(), Some("Ремонт"));
    assert_eq!(ids(&list(&h, &format!("?project={repair}")).await), [&a.id]);
    assert!(list(&h, &format!("?project={site}")).await.is_empty());
    assert_eq!(ids(&list(&h, "?project=none").await), [&b.id]);
    let t = patch(&h, &a.id, json!({"workspace_id": null})).await;
    assert!(t.workspace_id.is_none());
    assert_eq!(list(&h, "?project=none").await.len(), 2);
}

#[tokio::test]
async fn search_in_titles_and_messages() {
    let h = start().await;
    let a = h.create().await;
    h.say(&a.id, "Сравни смету кухни от Олега с прошлой", Some(M))
        .await;
    h.calls.next().await.answer(&["Новая смета дороже на 12%"]);
    h.wait_until(&a.id, is_end).await;
    let b = h.create().await;
    patch(&h, &b.id, json!({"title": "Подарок маме"})).await;
    // words from the answer, any case
    let hits = list(&h, "?q=%D0%94%D0%9E%D0%A0%D0%9E%D0%96%D0%95").await; // «ДОРОЖЕ»
    assert_eq!(ids(&hits), [&a.id]);
    assert!(hits[0].snippet.as_deref().unwrap().contains("дороже"));
    let hits = list(&h, "?q=%D0%BF%D0%BE%D0%B4%D0%B0%D1%80%D0%BE%D0%BA").await; // «подарок»
    assert_eq!(ids(&hits), [&b.id]);
    // the archive is searched separately
    patch(&h, &b.id, json!({"archived": true})).await;
    assert!(
        list(&h, "?q=%D0%BF%D0%BE%D0%B4%D0%B0%D1%80%D0%BE%D0%BA")
            .await
            .is_empty()
    );
    let hits = list(
        &h,
        "?archived=true&q=%D0%BF%D0%BE%D0%B4%D0%B0%D1%80%D0%BE%D0%BA",
    )
    .await;
    assert_eq!(ids(&hits), [&b.id]);
}

#[tokio::test]
async fn delete_and_undo() {
    let h = start().await;
    let a = h.create().await;
    let b = h.create().await;
    let r = send(
        &h,
        reqwest::Method::DELETE,
        &format!("/v1/threads/{}", a.id),
        json!({}),
    )
    .await;
    let d: ThreadDeleted = ok(r).await;
    assert_eq!(d.id, a.id);
    let deleted: jiff::Timestamp = d.deleted_at.parse().unwrap();
    let purge: jiff::Timestamp = d.purge_at.parse().unwrap();
    assert_eq!((purge - deleted).as_secs(), 30 * 86_400);
    // gone from every list and from reads
    assert_eq!(ids(&list(&h, "").await), [&b.id]);
    assert_eq!(
        h.get(&format!("/v1/threads/{}", a.id))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    let r = h
        .post(&format!("/v1/threads/{}/messages", a.id))
        .json(&json!({"text": "hi", "model": M}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 404);
    assert_eq!(ids(&list(&h, "?deleted=true").await), [&a.id]);
    // undo
    let t: Thread = ok(h
        .post(&format!("/v1/threads/{}/restore", a.id))
        .send()
        .await
        .unwrap())
    .await;
    assert!(t.deleted_at.is_none());
    assert_eq!(list(&h, "").await.len(), 2);
    assert!(list(&h, "?deleted=true").await.is_empty());
    // unknown thread
    let r = h.post("/v1/threads/nope/restore").send().await.unwrap();
    assert_eq!(r.status(), 404);
}

#[tokio::test]
async fn list_updates_are_announced() {
    let h = start().await;
    let r = h.get("/v1/threads/changes").send().await.unwrap();
    assert_eq!(r.status(), 200);
    let mut sse = common::SseReader::from_response(r);
    let t = h.create().await;
    let (name, data) = sse.next().await;
    assert_eq!(name, lh_proto::THREADS_CHANGED);
    let c: ThreadsChanged = serde_json::from_str(&data).unwrap();
    assert_eq!(c.thread_id.as_deref(), Some(t.id.as_str()));
    patch(&h, &t.id, json!({"pinned": true})).await;
    let (_, data) = sse.next().await;
    let c2: ThreadsChanged = serde_json::from_str(&data).unwrap();
    assert!(c2.version > c.version);
    send(
        &h,
        reqwest::Method::DELETE,
        &format!("/v1/threads/{}", t.id),
        json!({}),
    )
    .await;
    let (_, data) = sse.next().await;
    let c3: ThreadsChanged = serde_json::from_str(&data).unwrap();
    assert_eq!(c3.thread_id.as_deref(), Some(t.id.as_str()));
}

#[tokio::test]
async fn health_lists_the_feature() {
    let h = start().await;
    let health: lh_proto::Health = ok(h.get("/v1/health").send().await.unwrap()).await;
    assert!(health.features.iter().any(|f| f == "thread_organization"));
}
