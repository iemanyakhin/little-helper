//! cli-telegram scenarios: `lh telegram status|pair|unpair|test` against an in-process daemon
//! that polls a mock Bot API.

#[path = "../../lhd/tests/tg_mock/mod.rs"]
mod tg_mock;

use std::sync::Arc;
use std::time::Duration;

use assert_cmd::Command;
use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event};
use lh_platform::secrets::{MemoryStore, SecretStore};
use predicates::str::contains;
use tg_mock::{Mock, TOKEN};

const OWNER: i64 = 1001;
const SETTINGS: &str = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\n";

struct NoModel;

impl lhd::ModelClient for NoModel {
    fn stream(&self, _req: ChatRequest) -> BoxStream<'static, Event> {
        Box::pin(futures::stream::empty())
    }
}

struct Env {
    rt: tokio::runtime::Runtime,
    daemon: lhd::Daemon,
    mock: Mock,
    url: String,
    home: tempfile::TempDir,
}

impl Env {
    fn start() -> Env {
        let home = tempfile::tempdir().unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("settings.yaml"), SETTINGS).unwrap();
        let (daemon, addr, mock) = rt.block_on(async {
            lh_models::init_tls();
            let mock = Mock::start("little_helper_test_bot").await;
            let secrets = MemoryStore::new();
            secrets.set(lhd::telegram::ACCOUNT, TOKEN).unwrap();
            let cfg = lhd::telegram::Config {
                api_base: mock.url.clone(),
                secrets: Arc::new(secrets),
                poll_timeout_s: 1,
                backoff_min: Duration::from_millis(100),
                backoff_max: Duration::from_millis(500),
                idle_recheck: Duration::from_millis(50),
            };
            let o = lhd::Options::new(home.path().join("data"), config.clone(), Arc::new(NoModel))
                .with_telegram()
                .with_telegram_config(cfg);
            let d = lhd::Daemon::open(o).unwrap();
            let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
            let a = l.local_addr().unwrap();
            tokio::spawn(lhd::serve(l, d.router(), std::future::pending()));
            (d, a, mock)
        });
        Env {
            rt,
            daemon,
            mock,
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
            .env_remove("XDG_CONFIG_HOME");
        c
    }

    fn stdout(&self, args: &[&str]) -> String {
        let out = self
            .lh()
            .args(args)
            .assert()
            .success()
            .get_output()
            .stdout
            .clone();
        String::from_utf8(out).unwrap()
    }
}

/// cli-telegram "Status and pairing".
#[test]
fn status_and_pairing() {
    let e = Env::start();
    let s = e.stdout(&["telegram", "status"]);
    assert!(
        s.contains("@little_helper_test_bot") && s.contains("не привязан"),
        "{s}"
    );
    assert!(s.contains("Telegram: выключен"), "{s}");
    let p = e.stdout(&["telegram", "pair", "--no-wait"]);
    assert!(p.contains("t.me/little_helper_test_bot?start="), "{p}");
    let code = p
        .split("start=")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();
    assert_eq!(code.len(), 8, "{p}");
    e.rt.block_on(async {
        e.mock.push_text(OWNER, &format!("/start {code}"));
        assert_eq!(
            e.mock
                .wait_sent(OWNER, 1, Duration::from_secs(20))
                .await
                .len(),
            1
        );
    });
    let s = e.stdout(&["telegram", "status"]);
    assert!(s.contains("Владелец: @user1001 (чат 1001"), "{s}");
    assert!(
        s.contains("Telegram: включён") && s.contains("Опрос: работает"),
        "{s}"
    );
    let t = e.stdout(&["telegram", "test"]);
    assert!(t.contains("чат 1001"), "{t}");
    let sent = e.mock.sent_to(OWNER);
    assert!(sent[1]["text"].as_str().unwrap().contains("проверочное"));
    let u = e.stdout(&["telegram", "unpair"]);
    assert!(u.contains("Отвязано"), "{u}");
    assert!(e.stdout(&["telegram", "status"]).contains("не привязан"));
    e.rt.block_on(e.daemon.shutdown());
}

/// cli-telegram "Test without an owner".
#[test]
fn test_without_an_owner() {
    let e = Env::start();
    e.lh()
        .args(["telegram", "test"])
        .assert()
        .code(1)
        .stderr(contains("lh telegram pair"));
    e.rt.block_on(e.daemon.shutdown());
}
