//! git-backup scenarios on the CLI side (spec: git-backup "Backup CLI", "Automatic commits",
//! "Restore"): the `lh` binary against an in-process daemon over a temp `LH_HOME`; remotes are
//! local paths and the GitHub API is a local mock server (no network).

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use assert_cmd::Command;
use lh_proto::BackupStatus;
use predicates::prelude::PredicateBooleanExt;
use predicates::str::contains;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

struct Env {
    rt: tokio::runtime::Runtime,
    _daemon: lhd::Daemon,
    url: String,
    home: tempfile::TempDir,
}

impl Env {
    fn start(settings: &str) -> Env {
        let home = tempfile::tempdir().unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("settings.yaml"), settings).unwrap();
        let registry = lh_models::Registry::load(&config).unwrap();
        let models =
            lh_models::Client::new(registry, Arc::new(lh_platform::secrets::MemoryStore::new()));
        let (daemon, addr) = rt.block_on(async {
            let d = lhd::Daemon::open(lhd::Options::new(
                home.path().join("data"),
                config.clone(),
                Arc::new(models),
            ))
            .unwrap();
            let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
            let a = l.local_addr().unwrap();
            tokio::spawn(lhd::serve(l, d.router(), std::future::pending()));
            (d, a)
        });
        Env {
            rt,
            _daemon: daemon,
            url: format!("http://{addr}"),
            home,
        }
    }

    fn lh(&self) -> Command {
        let mut c = Command::cargo_bin("lh").unwrap();
        c.env("LH_HOME", self.home.path())
            .env("LH_SECRET_STORE", "memory")
            .env("LH_DAEMON", &self.url)
            .env_remove(lh_proto::API_TOKEN_ENV)
            .env_remove("XDG_CONFIG_HOME")
            // never the real GitHub: an unused local port unless a test sets its mock
            .env("LH_GITHUB_API", "http://127.0.0.1:9");
        c
    }

    fn status(&self) -> BackupStatus {
        let out = self
            .lh()
            .args(["backup", "status", "--json"])
            .assert()
            .success();
        serde_json::from_slice(&out.get_output().stdout).unwrap()
    }

    fn add(&self, text: &str) {
        self.lh().args(["memory", "add", text]).assert().success();
    }
}

fn git(dir: &Path, args: &[&str]) {
    let o = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

/// A GitHub API stand-in: `GET /repos/me/public` → 200, anything else → 404.
fn github_mock(rt: &tokio::runtime::Runtime) -> String {
    let l = rt
        .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
        .unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    rt.spawn(async move {
        loop {
            let Ok((mut s, _)) = l.accept().await else {
                return;
            };
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let n = s.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req.split_whitespace().nth(1).unwrap_or("");
                let (status, body) = if path == "/repos/me/public" {
                    ("200 OK", r#"{"private":false}"#)
                } else {
                    ("404 Not Found", r#"{"message":"Not Found"}"#)
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(resp.as_bytes()).await;
            });
        }
    });
    url
}

#[test]
fn public_remote_warning() {
    let e = Env::start("");
    let api = github_mock(&e.rt);
    // a public repository: warned, asked, and refused without a yes
    e.lh()
        .env("LH_GITHUB_API", &api)
        .args([
            "backup",
            "remote",
            "set",
            "https://github.com/me/public.git",
        ])
        .write_stdin("no\n")
        .assert()
        .failure()
        .stderr(contains("PUBLIC"))
        .stderr(contains("memory would be public"))
        .stderr(contains("Type yes to confirm"));
    assert_eq!(e.status().remote, None);
    // confirmed: set
    e.lh()
        .env("LH_GITHUB_API", &api)
        .args([
            "backup",
            "remote",
            "set",
            "https://github.com/me/public.git",
        ])
        .write_stdin("yes\n")
        .assert()
        .success()
        .stderr(contains("PUBLIC"));
    assert_eq!(
        e.status().remote.as_deref(),
        Some("https://github.com/me/public.git")
    );
    // a private repository (404 without auth): no warning, no question
    e.lh()
        .env("LH_GITHUB_API", &api)
        .args(["backup", "remote", "set", "git@github.com:me/private.git"])
        .assert()
        .success()
        .stderr(contains("PUBLIC").not());
    assert_eq!(
        e.status().remote.as_deref(),
        Some("git@github.com:me/private.git")
    );
    e.lh()
        .args(["backup", "remote", "clear"])
        .assert()
        .success();
    assert_eq!(e.status().remote, None);
}

#[test]
fn push_failure() {
    let e = Env::start("backup:\n  retry_s: 1\n");
    let remotes = tempfile::tempdir().unwrap();
    let remote = remotes.path().join("memory.git");
    e.lh()
        .args(["backup", "remote", "set", remote.to_str().unwrap()])
        .assert()
        .success()
        .stderr(contains("make sure this repository is private"));
    e.add("Любит горы");
    e.lh()
        .args(["backup", "now"])
        .assert()
        .success()
        .stdout(contains("committed"))
        .stdout(contains("1 added"));
    // the remote does not exist: the commit stays local, status shows the error and count
    let mut s = e.status();
    for _ in 0..100 {
        if s.push_error.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
        s = e.status();
    }
    assert!(s.push_error.is_some(), "{s:?}");
    assert_eq!(s.unpushed, 1);
    assert!(s.last_commit.is_some());
    e.lh()
        .args(["backup", "status"])
        .assert()
        .success()
        .stdout(contains("push:  FAILED, 1 commit not pushed, will retry"));
    // the daemon keeps answering, and retries later: once the remote exists the push succeeds
    std::fs::create_dir_all(&remote).unwrap();
    git(&remote, &["init", "-q", "--bare"]);
    for _ in 0..100 {
        s = e.status();
        if s.unpushed == 0 && s.push_error.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    assert_eq!((s.unpushed, s.push_error.as_deref()), (0, None), "{s:?}");
    e.lh()
        .args(["backup", "status"])
        .assert()
        .success()
        .stdout(contains("push:  up to date"));
}

#[test]
fn existing_memory_protected() {
    let src = Env::start("");
    src.add("Из бэкапа");
    src.lh().args(["backup", "now"]).assert().success();
    let dst = Env::start("");
    dst.add("Уже здесь");
    let list = |e: &Env| {
        let out = e
            .lh()
            .args(["memory", "list", "--history", "--json"])
            .assert()
            .success();
        String::from_utf8(out.get_output().stdout.clone()).unwrap()
    };
    let before = list(&dst);
    let source = src.home.path().join("data/backup");
    dst.lh()
        .args(["restore", source.to_str().unwrap()])
        .assert()
        .failure()
        .stderr(contains("nothing was changed"))
        .stderr(contains("--replace"));
    assert_eq!(list(&dst), before);
    assert!(!dst.home.path().join("data/backup").exists());
    // with --replace the backup wins and the old memory is kept aside
    dst.lh()
        .args(["restore", source.to_str().unwrap(), "--replace"])
        .assert()
        .success()
        .stdout(contains("restored 1 facts (1 current)"))
        .stdout(contains("previous memory and backup kept in"));
    let after = list(&dst);
    assert!(after.contains("Из бэкапа") && !after.contains("Уже здесь"));
}

#[test]
fn restore_into_empty_memory_from_a_relative_path() {
    let src = Env::start("");
    src.add("Перенос на новый Mac");
    src.lh().args(["backup", "now"]).assert().success();
    let dst = Env::start("");
    dst.lh()
        .current_dir(src.home.path().join("data"))
        .args(["restore", "backup"])
        .assert()
        .success()
        .stdout(contains("restored 1 facts (1 current)"))
        .stdout(contains("backup remote: "));
    dst.lh()
        .args(["memory", "list"])
        .assert()
        .success()
        .stdout(contains("Перенос на новый Mac"));
}
