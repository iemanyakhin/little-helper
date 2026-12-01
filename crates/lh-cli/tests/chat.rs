//! cli-chat and daemon-auth (client side) scenarios: the `lh` binary against an in-process daemon
//! whose model provider is the scripted mock server. Everything lives under a temp `LH_HOME`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use assert_cmd::Command;
use lh_models::mock::{MockServer, Reply};
use predicates::str::contains;

fn fixture(case: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../lh-models/tests/fixtures/openai-responses")
        .join(case)
}

/// A mock model server plus a daemon over `home`, both on one runtime kept alive by the test.
struct Env {
    rt: tokio::runtime::Runtime,
    mock: MockServer,
    url: String,
    home: tempfile::TempDir,
}

impl Env {
    fn start(script: Vec<Reply>) -> Env {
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
            rt,
            mock,
            url: format!("http://{addr}"),
            home,
        }
    }

    fn lh(&self) -> Command {
        lh_in(self.home.path(), &self.url)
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

fn thread_id(stderr: &[u8]) -> String {
    let s = String::from_utf8_lossy(stderr);
    s.lines()
        .find_map(|l| l.strip_prefix("thread: "))
        .unwrap_or_else(|| panic!("no thread id in stderr:\n{s}"))
        .trim()
        .to_string()
}

#[test]
fn new_conversation() {
    let env = Env::start(vec![Reply::sse_file(&fixture("text.sse"))]);
    let out = env
        .lh()
        .args(["chat", "-m", "mock/gpt-test", "Привет"])
        .assert()
        .success();
    let o = out.get_output();
    assert_eq!(String::from_utf8_lossy(&o.stdout), "Привет\n");
    let id = thread_id(&o.stderr);
    assert_eq!(id.len(), 36, "uuid: {id}");
    assert_eq!(env.mock.requests().len(), 1);
}

#[test]
fn continue_a_thread() {
    let env = Env::start(vec![Reply::sse_file(&fixture("text.sse"))]);
    let out = env
        .lh()
        .args(["chat", "-m", "mock/gpt-test", "Как дела?"])
        .assert()
        .success();
    let id = thread_id(&out.get_output().stderr);
    // no -m: the default model comes from settings.yaml
    std::fs::write(
        env.home.path().join("config/settings.yaml"),
        "default_model: mock/gpt-test\n",
    )
    .unwrap();
    env.lh()
        .args(["chat", "-t", &id, "А теперь кратко"])
        .assert()
        .success()
        .stderr(contains(format!("thread: {id}")));
    let reqs = env.mock.requests();
    assert_eq!(reqs.len(), 2);
    let body = reqs[1].json().to_string();
    let q1 = body.find("Как дела?").expect("first question sent");
    let a1 = body.find("Привет").expect("first answer sent");
    let q2 = body.find("А теперь кратко").expect("follow-up sent");
    assert!(q1 < a1 && a1 < q2, "{body}");
}

#[test]
fn daemon_not_running() {
    let home = tempfile::tempdir().unwrap();
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = format!("http://{}", l.local_addr().unwrap());
    drop(l);
    for args in [
        vec!["chat", "-m", "mock/x", "hi"],
        vec!["threads"],
        vec!["thread", "show", "x"],
    ] {
        lh_in(home.path(), &dead)
            .args(&args)
            .assert()
            .code(2)
            .stderr(contains("Start it with: lhd"));
    }
}

#[test]
fn transcript() {
    let env = Env::start(vec![Reply::sse_file(&fixture("text.sse"))]);
    let out = env
        .lh()
        .args(["chat", "-m", "mock/gpt-test", "Скажи привет"])
        .assert()
        .success();
    let id = thread_id(&out.get_output().stderr);
    let out = env.lh().args(["thread", "show", &id]).assert().success();
    let s = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    let u = s.find("you: Скажи привет").unwrap_or_else(|| panic!("{s}"));
    let a = s
        .find("assistant (mock/gpt-test): Привет")
        .unwrap_or_else(|| panic!("{s}"));
    assert!(u < a, "{s}");
    // and `lh threads` lists it with its title
    env.lh()
        .arg("threads")
        .assert()
        .success()
        .stdout(contains(&id))
        .stdout(contains("Скажи привет"));
}

#[test]
fn failed_turn_exits_1() {
    let env = Env::start(vec![Reply::status(
        401,
        r#"{"error":{"message":"bad key","type":"invalid_request_error"}}"#,
    )]);
    env.lh()
        .args(["chat", "-m", "mock/gpt-test", "hi"])
        .assert()
        .code(1)
        .stderr(contains("error [auth]"));
}

#[test]
fn cli_uses_the_token_transparently() {
    let env = Env::start(vec![]);
    env.lh().arg("threads").assert().success();
    // LH_API_TOKEN overrides the file: a wrong one is rejected …
    env.lh()
        .env(lh_proto::API_TOKEN_ENV, "0".repeat(64))
        .arg("threads")
        .assert()
        .code(1)
        .stderr(contains("unauthorized"));
    // … and the right one works from a home without the token file
    let token = std::fs::read_to_string(env.home.path().join("data/api-token")).unwrap();
    let other = tempfile::tempdir().unwrap();
    lh_in(other.path(), &env.url)
        .env(lh_proto::API_TOKEN_ENV, token.trim())
        .arg("threads")
        .assert()
        .success();
    drop(env.rt);
}
