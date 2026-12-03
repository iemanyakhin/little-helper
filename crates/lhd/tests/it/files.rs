//! File index, search API and the office/index tools over HTTP (specs: file-index,
//! office-read; changes add-file-index, add-office-read).

use crate::common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use common::{Harness, is_end};
use lh_proto::EventKind;
use lh_proto::files::{IndexStatus, SearchResponse};
use serde_json::{Value, json};

const M: &str = "fake/m";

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

fn home(h: &Harness) -> PathBuf {
    std::fs::canonicalize(h.home.path()).unwrap()
}

async fn ok<T: serde::de::DeserializeOwned>(r: reqwest::Response) -> T {
    let s = r.status();
    let t = r.text().await.unwrap();
    assert!(s.is_success(), "{s}: {t}");
    serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {t}"))
}

async fn status(h: &Harness) -> IndexStatus {
    ok(h.get("/v1/index").send().await.unwrap()).await
}

/// Wait until the index is idle with `files` files.
async fn wait_files(h: &Harness, files: u64) -> IndexStatus {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let s = status(h).await;
        if s.state == "idle" && s.files == files {
            return s;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "index never reached {files} files: {s:#?}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

async fn search(h: &Harness, q: &str, extra: &str) -> SearchResponse {
    ok(h.get(&format!("/v1/search?q={}{extra}", enc(q)))
        .send()
        .await
        .unwrap())
    .await
}

async fn add_root(h: &Harness, path: &Path) -> IndexStatus {
    ok(h.post("/v1/index/roots")
        .json(&json!({"path": path}))
        .send()
        .await
        .unwrap())
    .await
}

#[tokio::test]
async fn index_api_round_trip() {
    let h = start().await;
    let docs = home(&h).join("docs");
    lh_office::fixtures::sample_project(&docs).unwrap();
    let s = add_root(&h, &docs).await;
    assert!(s.enabled);
    let s = wait_files(&h, 6).await;
    let root = s
        .roots
        .iter()
        .find(|r| Path::new(&r.path) == docs)
        .expect("root listed");
    assert_eq!((root.source.as_str(), root.files), ("settings", 6));
    assert!(s.chunks >= 6 && s.bytes > 0, "{s:#?}");
    assert!(s.last.is_some());

    let r = search(&h, "итоговый бюджет", "").await;
    let g = &r.groups[0];
    assert_eq!(g.name, "Бюджет.xlsx", "{r:#?}");
    assert_eq!(g.kind, "spreadsheet");
    assert_eq!(g.hits[0].cite, "Бюджет.xlsx, Лист1!A4");
    assert_eq!(g.hits[0].locator, "Лист1!A4");
    // one group per file
    let mut names: Vec<&str> = r.groups.iter().map(|g| g.name.as_str()).collect();
    names.dedup();
    assert_eq!(names.len(), r.groups.len());
    // kind filter and errors
    let r = search(&h, "budget", "&kind=pdf").await;
    assert!(r.groups.iter().all(|g| g.kind == "pdf") && !r.groups.is_empty());
    let bad = h.get("/v1/search?q=x&kind=video").send().await.unwrap();
    assert_eq!(bad.status(), 400);
    let bad = h.get("/v1/search?q=x&project=nope").send().await.unwrap();
    assert_eq!(bad.status(), 404);

    // allowlist for the desktop opener
    let file = docs.join("Бюджет.xlsx");
    let r = h
        .get(&format!(
            "/v1/index/file?path={}",
            enc(&file.display().to_string())
        ))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let r = h
        .get(&format!("/v1/index/file?path={}", enc("/etc/hosts")))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 404);

    // Little Helper's own folders cannot be added
    let r = h
        .post("/v1/index/roots")
        .json(&json!({"path": h.data()}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 400);

    // remove: the files leave the index
    let r = h
        .http
        .delete(h.url(&format!(
            "/v1/index/roots?path={}",
            enc(&docs.display().to_string())
        )))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    wait_files(&h, 0).await;
    assert!(search(&h, "бюджет", "").await.groups.is_empty());
}

#[tokio::test]
async fn index_progress_over_sse() {
    let h = start().await;
    let docs = home(&h).join("docs");
    lh_office::fixtures::sample_project(&docs).unwrap();
    add_root(&h, &docs).await;
    wait_files(&h, 6).await;
    let r = h.get("/v1/index/events").send().await.unwrap();
    assert_eq!(r.status(), 200);
    let mut stream = r.bytes_stream();
    let r = h.post("/v1/index/rebuild").send().await.unwrap();
    assert_eq!(r.status(), 202);
    use futures::StreamExt;
    let mut text = String::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    while !text.contains("\"kind\":\"done\"") {
        let chunk = tokio::time::timeout_at(deadline, stream.next())
            .await
            .expect("no done event")
            .unwrap()
            .unwrap();
        text.push_str(&String::from_utf8_lossy(&chunk));
    }
    assert!(text.contains("event: index"), "{text}");
    assert!(text.contains("\"kind\":\"progress\""), "{text}");
    assert!(text.contains("\"indexed\":6"), "{text}");
    wait_files(&h, 6).await;
}

#[tokio::test]
async fn project_folders_are_indexed_automatically() {
    let h = start().await;
    let folder = home(&h).join("Projects/Аналитика продаж Q4");
    lh_office::fixtures::sample_project(&folder).unwrap();
    let plan: Value = ok(h
        .post("/v1/workspaces/adopt")
        .json(&json!({"path": folder, "confirm": true}))
        .send()
        .await
        .unwrap())
    .await;
    assert_eq!(plan["name"], "Аналитика продаж Q4");
    let s = wait_files(&h, 6).await;
    let root = s
        .roots
        .iter()
        .find(|r| r.source == "project")
        .expect("project root");
    assert_eq!(root.project_name.as_deref(), Some("Аналитика продаж Q4"));
    let r = search(
        &h,
        "тариф для Альфы",
        &format!("&project={}", enc("Аналитика продаж Q4")),
    )
    .await;
    assert_eq!(r.groups[0].name, "Встреча.pptx", "{r:#?}");
    assert_eq!(r.groups[0].projects, vec![root.project_id.clone().unwrap()]);
    assert!(r.groups[0].hits[0].label.starts_with("слайд 2"));
}

#[tokio::test]
async fn index_settings_validation() {
    let h = start().await;
    for patch in [
        json!({"index": {"max_file_mb": 0}}),
        json!({"index": {"roots": ["relative/dir"]}}),
    ] {
        let r = h
            .http
            .patch(h.url("/v1/settings"))
            .bearer_auth(&h.token)
            .json(&patch)
            .send()
            .await
            .unwrap();
        let st = r.status().as_u16();
        let t = r.text().await.unwrap();
        assert_eq!(st, 400, "{t}");
        assert!(t.contains("index."), "{t}");
    }
    let s: Value = ok(h.get("/v1/settings").send().await.unwrap()).await;
    let idx = &s["values"]["index"];
    assert_eq!(idx["enabled"], true, "{s}");
    assert_eq!(idx["max_file_mb"], 50);
    assert_eq!(idx["watch"], true);
}

/// Scenario 8 through the agent: `files_search` then `office_read`/`office_search`, after an
/// untrusted web page in the same turn, without approval requests.
#[tokio::test]
async fn ask_about_the_budget_through_the_agent() {
    let h = start().await;
    let docs = home(&h).join("docs");
    lh_office::fixtures::sample_project(&docs).unwrap();
    add_root(&h, &docs).await;
    wait_files(&h, 6).await;
    let budget = docs.join("Бюджет.xlsx").display().to_string();
    let t = h.create().await;
    h.say(&t.id, "итоговый бюджет", Some(M)).await;
    h.calls
        .next()
        .await
        .call_tools(&[("w", "web_page", json!({}))]);
    let c = h.calls.next().await;
    c.call_tools(&[
        ("s", "files_search", json!({"query": "итоговый бюджет"})),
        (
            "r",
            "office_read",
            json!({"path": budget, "locator": "Лист1"}),
        ),
        (
            "f",
            "office_search",
            json!({"path": budget, "query": "итоговый бюджет"}),
        ),
        ("x", "office_read", json!({"path": "/etc/hosts"})),
    ]);
    let c = h.calls.next().await;
    let (s, err) = c.result("s");
    assert!(!err, "{s}");
    assert!(s.contains("Бюджет.xlsx, Лист1!A4"), "{s}");
    assert!(
        s.starts_with("<<<DATA"),
        "untrusted output is a data block: {s}"
    );
    let (r, err) = c.result("r");
    assert!(!err, "{r}");
    assert!(r.contains("[Лист1!A4:C4] A4: Итоговый бюджет"), "{r}");
    assert!(r.contains("C4: 1234500 (=SUM(C2:C3))"), "{r}");
    let (f, err) = c.result("f");
    assert!(!err && f.contains("Бюджет.xlsx, Лист1!A4"), "{f}");
    let (x, err) = c.result("x");
    assert!(err, "outside roots and not indexed: {x}");
    c.answer(&["Итоговый бюджет — 1 234 500 (Бюджет.xlsx, Лист1!C4)."]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert!(
        !evs.iter()
            .any(|e| matches!(e.kind, EventKind::ApprovalRequested { .. })),
        "read tools never ask"
    );
}
