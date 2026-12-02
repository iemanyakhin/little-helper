//! cli-brief scenarios: `lh brief [--now] [--date] [--json]` against an in-process daemon over a
//! temp `LH_HOME` with a fixed clock and no model (the plain text is used).

use std::sync::Arc;

use assert_cmd::Command;
use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event};
use lh_proto::NewTask;
use lh_proto::brief::Brief;
use predicates::str::contains;

struct NoModel;

impl lhd::ModelClient for NoModel {
    fn stream(&self, _req: ChatRequest) -> BoxStream<'static, Event> {
        Box::pin(futures::stream::empty())
    }
}

struct Env {
    rt: tokio::runtime::Runtime,
    daemon: lhd::Daemon,
    url: String,
    home: tempfile::TempDir,
}

const ON: &str = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\nmodules:\n  productivity:\n    enabled: true\n";
const OFF: &str = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\n";

impl Env {
    fn start(settings: &str) -> Env {
        let home = tempfile::tempdir().unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("settings.yaml"), settings).unwrap();
        // 2026-12-01T09:48 Europe/Moscow (Tuesday)
        let now = "2026-12-01T06:48:00Z"
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_microsecond();
        let (daemon, addr) = rt.block_on(async {
            let mut o =
                lhd::Options::new(home.path().join("data"), config.clone(), Arc::new(NoModel));
            o.clock = Arc::new(move || now);
            let d = lhd::Daemon::open(o).unwrap();
            let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
            let a = l.local_addr().unwrap();
            tokio::spawn(lhd::serve(l, d.router(), std::future::pending()));
            (d, a)
        });
        Env {
            rt,
            daemon,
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

    fn add(&self, title: &str, due: Option<&str>) {
        self.rt
            .block_on(self.daemon.tasks().create(NewTask {
                title: title.into(),
                due: due.map(str::to_string),
                ..NewTask::default()
            }))
            .unwrap();
    }
}

/// cli-brief "Build now".
#[test]
fn build_now() {
    let e = Env::start(ON);
    e.add("Оплатить счёт", Some("2026-11-30"));
    e.add("Позвонить в банк", None);
    e.lh()
        .args(["brief", "--now"])
        .assert()
        .success()
        .stdout(contains("Сводка на вторник, 1 декабря."))
        .stdout(contains("Оплатить счёт — срок был 30 ноября"))
        .stdout(contains("1. Позвонить в банк"))
        .stdout(contains("(текст без модели: no model is set"));
    // shown again without --now, from storage
    e.lh()
        .arg("brief")
        .assert()
        .success()
        .stdout(contains("Сводка на вторник, 1 декабря."));
}

/// cli-brief "No brief yet".
#[test]
fn no_brief_yet() {
    let e = Env::start(ON);
    e.lh()
        .arg("brief")
        .assert()
        .success()
        .stdout(contains("lh brief --now"));
}

/// cli-brief "Another date as JSON".
#[test]
fn another_date_as_json() {
    let e = Env::start(ON);
    let out = e
        .lh()
        .args(["brief", "--now", "--date", "2026-12-05", "--json"])
        .assert()
        .success();
    let b: Brief = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(
        (b.date.as_str(), b.data.weekday.as_str()),
        ("2026-12-05", "sat")
    );
    assert!(b.data.quiet_day);
    e.lh()
        .args(["brief", "--date", "2026-12-05"])
        .assert()
        .success()
        .stdout(contains("Сводка на субботу, 5 декабря."));
    e.lh()
        .args(["brief", "--now", "--date", "05.12.2026"])
        .assert()
        .code(1)
        .stderr(contains("invalid_request"));
}

/// cli-brief "Module off".
#[test]
fn module_off() {
    let e = Env::start(OFF);
    e.lh()
        .args(["brief", "--now"])
        .assert()
        .code(1)
        .stderr(contains("lh module enable productivity"));
}
