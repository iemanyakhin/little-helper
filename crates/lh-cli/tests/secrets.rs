//! cli-models "Store a secret" and "List models" with and without a running daemon
//! (add-daemon-secret-writes): `lh` writes through the daemon when it runs and never opens the
//! local store then; without a daemon it writes locally and warns.

use std::sync::Arc;

use assert_cmd::Command;
use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event};
use lh_platform::secrets::{MemoryStore, SecretStore};
use predicates::prelude::PredicateBooleanExt;
use predicates::str::contains;

struct NoModel;

impl lhd::ModelClient for NoModel {
    fn stream(&self, _req: ChatRequest) -> BoxStream<'static, Event> {
        Box::pin(futures::stream::empty())
    }
}

struct Env {
    rt: tokio::runtime::Runtime,
    url: String,
    home: tempfile::TempDir,
    /// The daemon's secret store (separate from the CLI's local test store).
    store: Arc<MemoryStore>,
}

impl Env {
    fn start(models: Option<Arc<dyn lhd::ModelClient>>) -> Env {
        let home = tempfile::tempdir().unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        let store = Arc::new(MemoryStore::new());
        let s = store.clone();
        let addr = rt.block_on(async {
            lh_models::init_tls();
            let cfg = lhd::telegram::Config {
                secrets: s,
                ..lhd::telegram::Config::offline()
            };
            let o = lhd::Options::new(
                home.path().join("data"),
                config.clone(),
                models.unwrap_or_else(|| Arc::new(NoModel)),
            )
            .with_telegram_config(cfg);
            let d = lhd::Daemon::open(o).unwrap();
            let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
            let a = l.local_addr().unwrap();
            tokio::spawn(lhd::serve(l, d.router(), std::future::pending()));
            a
        });
        Env {
            rt,
            url: format!("http://{addr}"),
            home,
            store,
        }
    }

    fn lh(&self) -> Command {
        lh(self.home.path(), &self.url)
    }

    /// The CLI's own store (`LH_SECRET_STORE=memory` persisted under `LH_HOME`).
    fn local(&self) -> Box<dyn SecretStore> {
        local(self.home.path())
    }
}

fn lh(home: &std::path::Path, daemon: &str) -> Command {
    let mut c = Command::cargo_bin("lh").unwrap();
    c.env("LH_HOME", home)
        .env("LH_SECRET_STORE", "memory")
        .env("LH_DAEMON", daemon)
        .env_remove(lh_proto::API_TOKEN_ENV)
        .env_remove("XDG_CONFIG_HOME");
    c
}

fn local(home: &std::path::Path) -> Box<dyn SecretStore> {
    lh_platform::secrets::select(
        Some("memory"),
        home.to_str(),
        lh_platform::secrets::DEFAULT_TIMEOUT,
    )
    .unwrap()
}

/// cli-models "Set goes through a running daemon".
#[test]
fn set_goes_through_a_running_daemon() {
    let env = Env::start(None);
    env.lh()
        .args(["secret", "set", "kimi"])
        .write_stdin("sk-test\n")
        .assert()
        .success()
        .stdout(contains("through the daemon").and(contains("sk-test").not()))
        .stderr(contains("warning").not());
    assert_eq!(env.store.get("kimi").unwrap().as_deref(), Some("sk-test"));
    assert!(
        !env.home.path().join("secrets.test.json").exists(),
        "lh wrote the local store"
    );

    env.lh()
        .args(["secret", "list", "kimi", "openai"])
        .assert()
        .success()
        .stdout(
            contains("kimi")
                .and(contains("stored"))
                .and(contains("openai"))
                .and(contains("missing"))
                .and(contains("sk-test").not()),
        );

    env.lh()
        .args(["secret", "rm", "kimi"])
        .assert()
        .success()
        .stdout(contains("deleted secret `kimi`"));
    assert_eq!(env.store.get("kimi").unwrap(), None);
    assert!(!env.home.path().join("secrets.test.json").exists());
    drop(env.rt);
}

/// cli-models "Fallback without a daemon".
#[test]
fn fallback_without_a_daemon() {
    let home = tempfile::tempdir().unwrap();
    // A token is known but nothing listens at the address.
    let data = home.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join(lh_proto::API_TOKEN_FILE), "f".repeat(64)).unwrap();
    lh(home.path(), "http://127.0.0.1:9")
        .args(["secret", "set", "kimi"])
        .write_stdin("sk-test")
        .assert()
        .success()
        .stderr(contains("the daemon is not running"))
        .stdout(contains("sk-test").not());
    assert_eq!(
        local(home.path()).get("kimi").unwrap().as_deref(),
        Some("sk-test")
    );
    lh(home.path(), "http://127.0.0.1:9")
        .args(["secret", "list", "kimi"])
        .assert()
        .success()
        .stdout(contains("stored"));
    lh(home.path(), "http://127.0.0.1:9")
        .args(["secret", "delete", "kimi"])
        .assert()
        .success()
        .stderr(contains("the daemon is not running"));
    assert_eq!(local(home.path()).get("kimi").unwrap(), None);
}

/// A running daemon's refusal is reported; `lh` does not write locally instead.
#[test]
fn daemon_error_is_not_a_fallback() {
    let env = Env::start(None);
    env.lh()
        .args(["secret", "set", "kimi"])
        .env(lh_proto::API_TOKEN_ENV, "0".repeat(64))
        .write_stdin("sk-test")
        .assert()
        .code(1)
        .stderr(contains("unauthorized"));
    assert_eq!(env.local().get("kimi").unwrap(), None);
    assert_eq!(env.store.get("kimi").unwrap(), None);
}

/// cli-models "Key status from the daemon".
#[test]
fn key_status_from_the_daemon() {
    let daemon_keys = MemoryStore::new();
    daemon_keys.set("openai", "sk-daemon").unwrap();
    let client: Arc<dyn lhd::ModelClient> = Arc::new(lh_models::Client::new(
        lh_models::Registry::presets(),
        Arc::new(daemon_keys),
    ));
    let env = Env::start(Some(client));
    env.lh()
        .args(["models", "openai"])
        .assert()
        .success()
        .stdout(contains("key: ok").and(contains("sk-daemon").not()));
    // Without the daemon the same command reads the (empty) local store.
    lh(env.home.path(), "http://127.0.0.1:9")
        .args(["models", "openai"])
        .assert()
        .success()
        .stdout(contains("key: missing (keychain:openai)"));
}
