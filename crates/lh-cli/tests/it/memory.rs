//! memory-facts and memory-review scenarios on the CLI side: the `lh` binary against an
//! in-process daemon (model provider: the scripted mock server). Everything lives under a temp
//! `LH_HOME`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use assert_cmd::Command;
use lh_models::mock::{MockServer, Reply};
use lh_proto::{FactList, FactSource};
use predicates::prelude::*;
use predicates::str::contains;

fn fixture(case: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../lh-models/tests/fixtures/openai-responses")
        .join(case)
}

struct Env {
    _rt: tokio::runtime::Runtime,
    mock: MockServer,
    url: String,
    home: tempfile::TempDir,
}

impl Env {
    fn start(script: Vec<Reply>, settings: &str) -> Env {
        let home = tempfile::tempdir().unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mock = rt.block_on(MockServer::start(script));
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("providers.yaml"),
            format!(
                "mock:\n  protocol: openai-responses\n  base_url: {}\n  key: none\n",
                mock.url()
            ),
        )
        .unwrap();
        std::fs::write(config.join("settings.yaml"), settings).unwrap();
        let registry = lh_models::Registry::load(&config).unwrap();
        let models =
            lh_models::Client::new(registry, Arc::new(lh_platform::secrets::MemoryStore::new()));
        let addr = rt.block_on(async {
            let d = lhd::Daemon::open(lhd::Options::new(
                home.path().join("data"),
                config.clone(),
                Arc::new(models),
            ))
            .unwrap();
            let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
            let a = l.local_addr().unwrap();
            tokio::spawn(lhd::serve(l, d.router(), std::future::pending()));
            a
        });
        Env {
            _rt: rt,
            mock,
            url: format!("http://{addr}"),
            home,
        }
    }

    fn lh(&self) -> Command {
        lh_in(self.home.path(), &self.url)
    }

    fn list(&self, args: &[&str]) -> FactList {
        let out = self
            .lh()
            .args(["memory", "list", "--json"])
            .args(args)
            .assert()
            .success();
        serde_json::from_slice(&out.get_output().stdout).unwrap()
    }
}

fn lh_in(home: &Path, daemon: &str) -> Command {
    let mut c = Command::cargo_bin("lh").unwrap();
    c.env("LH_HOME", home)
        .env("LH_SECRET_STORE", "memory")
        .env("LH_DAEMON", daemon)
        .env_remove(lh_proto::API_TOKEN_ENV)
        .env_remove("XDG_CONFIG_HOME");
    c
}

/// An OpenAI Responses stream whose final text is `text` (built from the structured fixture).
fn text_reply(text: &str) -> Reply {
    let fx = std::fs::read_to_string(fixture("structured_valid.sse")).unwrap();
    let esc = serde_json::to_string(text).unwrap();
    let esc = &esc[1..esc.len() - 1];
    let body = fx
        .replace(r#""delta": "{\"kind\":""#, &format!(r#""delta": "{esc}""#))
        .replace(r#""delta": "\"weekday\"}""#, r#""delta": """#)
        .replace(r#"{\"kind\":\"weekday\"}"#, esc);
    Reply::sse(&body)
}

#[test]
fn manual_fact() {
    let env = Env::start(vec![], "");
    let before = jiff::Timestamp::now();
    env.lh()
        .args(["memory", "add", "Пишу отчёты по ГОСТ", "--kind", "rule"])
        .assert()
        .success()
        .stdout(contains("Пишу отчёты по ГОСТ"));
    let after = jiff::Timestamp::now();
    let l = env.list(&[]);
    assert_eq!(l.facts.len(), 1);
    let f = &l.facts[0];
    assert_eq!(f.text, "Пишу отчёты по ГОСТ");
    assert_eq!(f.source, FactSource::Manual);
    assert_eq!(f.confidence, 1.0);
    assert!(f.valid_to.is_none(), "current");
    let vf: jiff::Timestamp = f.valid_from.parse().unwrap();
    assert!(before <= vf && vf <= after, "valid_from = now: {vf}");
    env.lh()
        .args(["memory", "list"])
        .assert()
        .success()
        .stdout(contains("rule").and(contains("Пишу отчёты по ГОСТ")));
}

#[test]
fn cli_edit_show_forget_pin_private() {
    let env = Env::start(vec![], "");
    env.lh()
        .args(["memory", "add", "Живу в Москве", "--entity", "город"])
        .assert()
        .success();
    let id = env.list(&[]).facts[0].id.clone();
    env.lh()
        .args(["memory", "edit", &id, "Живу в Санкт-Петербурге"])
        .assert()
        .success()
        .stdout(contains("new version"));
    let cur = env.list(&[]).facts;
    assert_eq!(cur.len(), 1);
    assert_eq!(cur[0].text, "Живу в Санкт-Петербурге");
    let new_id = cur[0].id.clone();
    env.lh()
        .args(["memory", "show", &new_id])
        .assert()
        .success()
        .stdout(contains("history").and(contains("Живу в Москве")));
    env.lh().args(["memory", "pin", &new_id]).assert().success();
    env.lh()
        .args(["memory", "private", &new_id])
        .assert()
        .success()
        .stdout(contains("[pinned]").and(contains("[private]")));
    env.lh()
        .args(["memory", "forget", &new_id])
        .assert()
        .success();
    assert!(env.list(&[]).facts.is_empty());
    assert_eq!(env.list(&["--history"]).facts.len(), 2);
    env.lh()
        .args(["memory", "list", "--kind", "mood"])
        .assert()
        .failure()
        .stderr(contains("invalid_request"));
}

/// cli-memory "History printed": after one edit, `lh memory show <new id>` prints both versions
/// with their validity periods, plus kind, flags, validity and source.
#[test]
fn history_printed() {
    let env = Env::start(vec![], "");
    env.lh()
        .args(["memory", "add", "Живу в Москве", "--pin"])
        .assert()
        .success();
    let old = env.list(&[]).facts[0].clone();
    env.lh()
        .args(["memory", "edit", &old.id, "Живу в Казани"])
        .assert()
        .success();
    let hist = env.list(&["--history"]).facts;
    let new = hist.iter().find(|f| f.valid_to.is_none()).unwrap().clone();
    let old = hist.iter().find(|f| f.id == old.id).unwrap().clone();
    let old_to = old.valid_to.clone().expect("the old version is closed");
    let out = env
        .lh()
        .args(["memory", "show", &new.id])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let out = String::from_utf8(out).unwrap();
    assert!(out.contains("Живу в Казани"), "{out}");
    assert!(out.contains("kind: fact"), "{out}");
    assert!(out.contains("flags: pinned"), "{out}");
    assert!(out.contains("source: manual"), "{out}");
    assert!(
        out.contains(&format!("{} – {}  Живу в Москве", old.valid_from, old_to)),
        "old version with its period: {out}"
    );
    assert!(
        out.contains(&format!("{} – now  Живу в Казани", new.valid_from)),
        "new version with its period: {out}"
    );
    // the old id shows the same history, marked as no longer current
    env.lh()
        .args(["memory", "show", &old.id])
        .assert()
        .success()
        .stdout(contains("no longer current").and(contains("Живу в Казани")));
}

#[test]
fn cli_erase_asks_for_confirmation() {
    let env = Env::start(vec![], "");
    env.lh()
        .args(["memory", "add", "Пишу отчёты по ГОСТ"])
        .assert()
        .success();
    let id = env.list(&[]).facts[0].id.clone();
    env.lh()
        .args(["memory", "erase", &id])
        .write_stdin("no\n")
        .assert()
        .failure()
        .stderr(contains("not erased"));
    assert_eq!(env.list(&[]).facts.len(), 1, "still there");
    env.lh()
        .args(["memory", "erase", &id])
        .write_stdin("yes\n")
        .assert()
        .success()
        .stdout(contains("erased"));
    assert!(env.list(&["--history"]).facts.is_empty());
}

#[test]
fn cli_review_accept_with_edit() {
    let extraction = r#"{"candidates":[{"text":"Живёт в Казани","kind":"fact","entities":["казань"],"private":false,"replaces_fact_id":null},{"text":"Любит переезды","kind":"preference","entities":[],"private":false,"replaces_fact_id":null}]}"#;
    let env = Env::start(
        vec![
            Reply::sse_file(&fixture("text.sse")),
            text_reply(extraction),
        ],
        "memory:\n  extract_model: mock/extract\n",
    );
    env.lh()
        .args(["chat", "-m", "mock/gpt-test", "Я переехал в Казань"])
        .assert()
        .success();
    // extraction runs after the turn; wait for the queue
    let mut ready = false;
    for _ in 0..100 {
        let out = env
            .lh()
            .args(["memory", "review"])
            .write_stdin("q\n")
            .assert()
            .success();
        if !String::from_utf8_lossy(&out.get_output().stdout).contains("nothing to review") {
            ready = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(
        ready,
        "no candidates; requests: {}",
        env.mock.requests().len()
    );
    let reqs = env.mock.requests();
    assert!(
        reqs[1].json()["text"].to_string().contains("json_schema")
            || reqs[1].json().to_string().contains("candidates"),
        "structured extraction request"
    );
    env.lh()
        .args(["memory", "review"])
        .write_stdin("e\nЖивёт в Казани с декабря 2026\nr\n")
        .assert()
        .success()
        .stdout(
            contains("Живёт в Казани")
                .and(contains("remembered"))
                .and(contains("rejected"))
                .and(contains("accepted 1, rejected 1")),
        );
    let facts = env.list(&[]).facts;
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].text, "Живёт в Казани с декабря 2026");
    env.lh()
        .args(["memory", "review"])
        .assert()
        .success()
        .stdout(contains("nothing to review"));
}

/// add-memory-retrieval: `lh memory reindex` rebuilds the search index from the store.
#[test]
fn cli_reindex() {
    let env = Env::start(vec![], "");
    env.lh()
        .args(["memory", "add", "Пишу отчёты по ГОСТ"])
        .assert()
        .success();
    env.lh()
        .args(["memory", "add", "Не пьёт кофе"])
        .assert()
        .success();
    env.lh()
        .args(["memory", "reindex"])
        .assert()
        .success()
        .stdout(contains("search index rebuilt: 2 facts"));
}
