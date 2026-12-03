//! cli-index scenarios: `lh index …` and `lh search` against an in-process daemon over a temp
//! `LH_HOME` (no model).

use std::sync::Arc;
use std::time::{Duration, Instant};

use assert_cmd::Command;
use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event};
use predicates::prelude::PredicateBooleanExt;
use predicates::str::contains;

struct NoModel;

impl lhd::ModelClient for NoModel {
    fn stream(&self, _req: ChatRequest) -> BoxStream<'static, Event> {
        Box::pin(futures::stream::empty())
    }
}

struct Env {
    _rt: tokio::runtime::Runtime,
    url: String,
    home: tempfile::TempDir,
    root: std::path::PathBuf,
}

impl Env {
    fn start() -> Env {
        let home = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(home.path()).unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("settings.yaml"),
            format!(
                "memory:\n  engine: sqlite\n  extract: false\nprojects:\n  root: \"{}\"\n",
                root.join("Projects").display()
            ),
        )
        .unwrap();
        let addr = rt.block_on(async {
            let o = lhd::Options::new(home.path().join("data"), config.clone(), Arc::new(NoModel));
            let d = lhd::Daemon::open(o).unwrap();
            let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
            let a = l.local_addr().unwrap();
            tokio::spawn(lhd::serve(l, d.router(), std::future::pending()));
            a
        });
        Env {
            _rt: rt,
            url: format!("http://{addr}"),
            home,
            root,
        }
    }

    fn lh(&self) -> Command {
        let mut c = Command::cargo_bin("lh").unwrap();
        c.env("LH_HOME", self.home.path())
            .env("LH_SECRET_STORE", "memory")
            .env("LH_DAEMON", &self.url)
            .env_remove(lh_proto::API_TOKEN_ENV)
            .env_remove("XDG_CONFIG_HOME");
        c
    }

    fn status(&self) -> serde_json::Value {
        let out = self
            .lh()
            .args(["index", "status", "--json"])
            .output()
            .unwrap();
        assert!(out.status.success());
        serde_json::from_slice(&out.stdout).unwrap()
    }
}

/// cli-index "Index CLI round trip".
#[test]
fn index_cli_round_trip() {
    let e = Env::start();
    let docs = e.root.join("docs");
    lh_office::fixtures::sample_project(&docs).unwrap();
    e.lh()
        .args(["index", "add"])
        .arg(&docs)
        .assert()
        .success()
        .stdout(contains("Папка добавлена в индекс"));
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let s = e.status();
        if s["state"] == "idle" && s["files"] == 6 {
            break;
        }
        assert!(Instant::now() < deadline, "{s}");
        std::thread::sleep(Duration::from_millis(100));
    }
    e.lh()
        .args(["index", "status"])
        .assert()
        .success()
        .stdout(contains(docs.display().to_string()).and(contains("Файлов: 6")));
    e.lh()
        .args(["search", "итоговый бюджет"])
        .assert()
        .success()
        .stdout(contains("Бюджет.xlsx").and(contains("Лист1!A4")));
    e.lh()
        .args(["index", "rebuild"])
        .assert()
        .success()
        .stdout(contains("Файлов: 6"));
    e.lh()
        .args(["index", "rm"])
        .arg(&docs)
        .assert()
        .success()
        .stdout(contains("больше не индексируется"));
    let s = e.status();
    assert!(
        !s["roots"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["path"] == docs.display().to_string()),
        "{s}"
    );
}

/// cli-index "Search filtered by project".
#[test]
fn search_filtered_by_project() {
    let e = Env::start();
    e.lh()
        .args(["search", "бюджет", "--project", "nope"])
        .assert()
        .failure()
        .stderr(contains("project `nope` not found"));
}
