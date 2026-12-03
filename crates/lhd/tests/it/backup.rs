//! git-backup scenarios over HTTP (spec: git-backup): an in-process daemon over a temp home,
//! git as the CLI, local repositories only (no network).

use crate::common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use lh_memory::search::SearchOptions;
use lh_proto::{BackupDone, BackupStatus, FactList, MemoryFact, Restored};
use serde_json::{Value, json};

struct Env {
    home: tempfile::TempDir,
    daemon: lhd::Daemon,
    url: String,
    http: reqwest::Client,
}

impl Env {
    async fn start(settings: &str) -> Env {
        lh_models::init_tls();
        let home = tempfile::tempdir().unwrap();
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("settings.yaml"), settings).unwrap();
        let (model, _calls) = common::fake_model();
        let daemon = lhd::Daemon::open(
            lhd::Options::new(home.path().join("data"), config, model)
                .with_cache(home.path().join("cache")),
        )
        .unwrap();
        let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(lhd::serve(l, daemon.router(), std::future::pending()));
        Env {
            home,
            daemon,
            url,
            http: reqwest::Client::new(),
        }
    }

    fn backup_dir(&self) -> PathBuf {
        self.home.path().join("data/backup")
    }

    async fn call(&self, m: reqwest::Method, path: &str, body: Option<Value>) -> (u16, Value) {
        let mut r = self
            .http
            .request(m, format!("{}{path}", self.url))
            .bearer_auth(self.daemon.token());
        if let Some(b) = body {
            r = r.json(&b);
        }
        let r = r.send().await.unwrap();
        let status = r.status().as_u16();
        (status, r.json().await.unwrap_or(Value::Null))
    }

    async fn post(&self, path: &str, body: Value) -> Value {
        let (s, v) = self.call(reqwest::Method::POST, path, Some(body)).await;
        assert!((200..300).contains(&s), "{path}: {s} {v}");
        v
    }

    async fn add(&self, body: Value) -> MemoryFact {
        serde_json::from_value(self.post("/v1/memory/facts", body).await).unwrap()
    }

    async fn now(&self) -> BackupDone {
        serde_json::from_value(self.post("/v1/backup/now", json!({})).await).unwrap()
    }

    async fn status(&self) -> BackupStatus {
        let (s, v) = self.call(reqwest::Method::GET, "/v1/backup", None).await;
        assert_eq!(s, 200, "{v}");
        serde_json::from_value(v).unwrap()
    }

    /// Every fact, current and past, sorted by id.
    async fn all(&self) -> Vec<MemoryFact> {
        let (s, v) = self
            .call(reqwest::Method::GET, "/v1/memory/facts?history=true", None)
            .await;
        assert_eq!(s, 200, "{v}");
        let mut f = serde_json::from_value::<FactList>(v).unwrap().facts;
        f.sort_by(|a, b| a.id.cmp(&b.id));
        f
    }
}

fn git(dir: &Path, args: &[&str]) -> String {
    let o = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn commits(dir: &Path) -> usize {
    git(dir, &["rev-list", "--count", "HEAD"])
        .trim()
        .parse()
        .unwrap()
}

/// Text of every file in the backup work tree and of the whole git history.
fn everything(dir: &Path) -> String {
    let mut s = String::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_file() {
            s.push_str(&std::fs::read_to_string(&p).unwrap());
        }
    }
    s.push_str(&git(dir, &["log", "-p", "--all"]));
    s
}

#[tokio::test]
async fn stable_output() {
    let e = Env::start("").await;
    let a = e
        .add(json!({"text": "Пьёт зелёный чай", "kind": "preference", "entities": ["чай"]}))
        .await;
    let p = e
        .post(
            &format!("/v1/memory/facts/{}/pin", a.id),
            json!({"pinned": true}),
        )
        .await;
    assert_eq!(p["pinned"], true);
    let first = e.now().await;
    assert!(first.committed && first.facts == 1 && first.entities == 1);
    let dir = e.backup_dir();
    let files = [
        "facts.jsonl",
        "entities.jsonl",
        "README.md",
        "settings.yaml",
    ];
    let before: Vec<Vec<u8>> = files
        .iter()
        .map(|f| std::fs::read(dir.join(f)).unwrap())
        .collect();
    let second = e.now().await;
    assert!(!second.committed, "no memory change, no commit");
    assert_eq!(
        git(&dir, &["status", "--porcelain"]),
        "",
        "git sees no changes"
    );
    let after: Vec<Vec<u8>> = files
        .iter()
        .map(|f| std::fs::read(dir.join(f)).unwrap())
        .collect();
    assert_eq!(before, after, "byte-identical export");
    assert_eq!(commits(&dir), 1);
    // the format: one object per line, fixed key order
    let line = std::fs::read_to_string(dir.join("facts.jsonl")).unwrap();
    assert!(
        line.starts_with(&format!(
            "{{\"id\":\"{}\",\"text\":\"Пьёт зелёный чай\",\"kind\":\"preference\"",
            a.id
        )),
        "{line}"
    );
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%an <%ae>"]).trim(),
        "Little Helper <lh@localhost>"
    );
    let s = e.status().await;
    assert!(!s.pending && s.initialized && s.remote.is_none());
}

#[tokio::test]
async fn private_facts_excluded() {
    let e = Env::start("").await;
    e.add(json!({"text": "Открытый факт"})).await;
    e.add(json!({"text": "Диагноз: секрет", "private": true}))
        .await;
    // an old version of a fact that became private must not leak either
    let old = e.add(json!({"text": "Адрес: улица Первая"})).await;
    let (s, new) = e
        .call(
            reqwest::Method::PATCH,
            &format!("/v1/memory/facts/{}", old.id),
            Some(json!({"text": "Адрес: улица Вторая"})),
        )
        .await;
    assert_eq!(s, 200, "{new}");
    let id = new["id"].as_str().unwrap();
    e.post(
        &format!("/v1/memory/facts/{id}/private"),
        json!({"private": true}),
    )
    .await;
    let done = e.now().await;
    assert_eq!((done.facts, done.private_excluded), (1, 3));
    let all = everything(&e.backup_dir());
    assert!(all.contains("Открытый факт"));
    for secret in ["Диагноз", "улица Первая", "улица Вторая"] {
        assert!(!all.contains(secret), "{secret} leaked");
    }
}

#[tokio::test]
async fn commit_message_summary() {
    let e = Env::start("backup:\n  debounce_s: 1\n").await;
    let a = e.add(json!({"text": "Работает в банке"})).await;
    e.now().await;
    let dir = e.backup_dir();
    assert_eq!(commits(&dir), 1);
    e.add(json!({"text": "Любит горы"})).await;
    e.add(json!({"text": "Играет на гитаре"})).await;
    e.post(&format!("/v1/memory/facts/{}/forget", a.id), json!({}))
        .await;
    // the commit waits for the quiet period
    let s = e.status().await;
    assert!(s.pending, "{s:?}");
    assert!(s.commit_in_s.is_some(), "{s:?}");
    for _ in 0..100 {
        if commits(&dir) == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(
        commits(&dir),
        2,
        "a debounced commit after the quiet period"
    );
    let msg = git(&dir, &["log", "-1", "--format=%B"]);
    assert_eq!(msg.trim(), "memory: 2 added, 1 forgotten");
    assert!(!e.status().await.pending);
}

#[tokio::test]
async fn round_trip() {
    let src = Env::start("backup:\n  include_private: true\n").await;
    let old = src
        .add(json!({"text": "Живу в Москве", "kind": "fact", "entities": ["город"]}))
        .await;
    let (s, _) = src
        .call(
            reqwest::Method::PATCH,
            &format!("/v1/memory/facts/{}", old.id),
            Some(json!({"text": "Живу в Казани", "entities": ["город", "казань"]})),
        )
        .await;
    assert_eq!(s, 200);
    let p = src
        .add(json!({"text": "Отвечать коротко", "kind": "rule"}))
        .await;
    src.post(
        &format!("/v1/memory/facts/{}/pin", p.id),
        json!({"pinned": true}),
    )
    .await;
    src.add(json!({"text": "Аллергия на орехи", "private": true}))
        .await;
    let gone = src.add(json!({"text": "Учится на курсах"})).await;
    src.post(&format!("/v1/memory/facts/{}/forget", gone.id), json!({}))
        .await;
    assert!(src.now().await.committed);
    let want = src.all().await;
    assert_eq!(want.len(), 5);

    let dst = Env::start("backup:\n  include_private: true\n").await;
    let source = src.backup_dir().display().to_string();
    let r: Restored = serde_json::from_value(
        dst.post("/v1/backup/restore", json!({"source": source}))
            .await,
    )
    .unwrap();
    assert_eq!((r.facts, r.current), (5, 3));
    assert_eq!(r.remote.as_deref(), Some(source.as_str()), "same remote");
    assert!(r.previous.is_none());
    assert_eq!(dst.all().await, want, "same facts, histories and flags");
    let new_id = &want.iter().find(|f| f.text == "Живу в Казани").unwrap().id;
    let (_, h) = dst
        .call(
            reqwest::Method::GET,
            &format!("/v1/memory/facts/{new_id}/history"),
            None,
        )
        .await;
    assert_eq!(h["facts"].as_array().unwrap().len(), 2);
    // the search index was rebuilt from the restored store
    let found = dst
        .daemon
        .threads()
        .memory()
        .search(
            "казань",
            SearchOptions {
                limit: 5,
                include_history: false,
                include_private: true,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        found.first().map(|f| f.fact.id.as_str()),
        Some(new_id.as_str())
    );
    // the clone is the new backup: exporting the restored store changes nothing
    assert!(!dst.now().await.committed);
    assert_eq!(git(&dst.backup_dir(), &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn restore_refuses_existing_memory_and_replace_keeps_a_copy() {
    let src = Env::start("").await;
    src.add(json!({"text": "Из бэкапа"})).await;
    src.now().await;
    let dst = Env::start("").await;
    dst.add(json!({"text": "Уже здесь"})).await;
    let before = dst.all().await;
    let source = src.backup_dir().display().to_string();
    let (s, v) = dst
        .call(
            reqwest::Method::POST,
            "/v1/backup/restore",
            Some(json!({"source": source})),
        )
        .await;
    assert_eq!(s, 409, "{v}");
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("--replace")
    );
    assert_eq!(dst.all().await, before, "nothing changed");
    let r: Restored = serde_json::from_value(
        dst.post(
            "/v1/backup/restore",
            json!({"source": source, "replace": true}),
        )
        .await,
    )
    .unwrap();
    let texts: Vec<String> = dst.all().await.into_iter().map(|f| f.text).collect();
    assert_eq!(texts, ["Из бэкапа"]);
    let prev = PathBuf::from(r.previous.expect("copy of the old store"));
    let kept = std::fs::read_to_string(prev.join("facts.jsonl")).unwrap();
    assert!(kept.contains("Уже здесь"));
}

#[tokio::test]
async fn restore_rejects_a_repository_without_facts() {
    let dst = Env::start("").await;
    let empty = tempfile::tempdir().unwrap();
    git(empty.path(), &["init", "-q"]);
    git(
        empty.path(),
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "x",
        ],
    );
    let (s, v) = dst
        .call(
            reqwest::Method::POST,
            "/v1/backup/restore",
            Some(json!({"source": empty.path().display().to_string()})),
        )
        .await;
    assert_eq!(s, 400, "{v}");
    assert!(!dst.backup_dir().exists());
    let leftovers: Vec<_> = std::fs::read_dir(dst.home.path().join("data"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("backup"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}
