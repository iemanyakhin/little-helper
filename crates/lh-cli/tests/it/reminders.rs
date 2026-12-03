//! cli-reminders scenarios: `lh remind` and `lh reminders` against an in-process daemon over a temp `LH_HOME` with a
//! fixed clock and no model (the plain text is used).

use std::sync::Arc;

use assert_cmd::Command;
use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event};
use lh_proto::reminders::Reminder;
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
        // Tuesday 2026-12-01 09:00 Europe/Moscow
        let now = "2026-12-01T06:00:00Z"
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
}

/// cli-reminders "Remind by a phrase".
#[test]
fn remind_by_a_phrase() {
    let e = Env::start(OFF);
    e.lh()
        .args(["remind", "завтра", "в", "10", "позвонить", "Олегу"])
        .assert()
        .success()
        .stdout(contains("Напомню 2026-12-02 10:00: позвонить Олегу"));
    let out = e
        .lh()
        .args([
            "remind",
            "купить хлеб",
            "--at",
            "в пятницу в 18:00",
            "--json",
        ])
        .assert()
        .success();
    let r: Reminder = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(r.due, "2026-12-04T18:00:00+03:00");
    e.lh()
        .arg("reminders")
        .assert()
        .success()
        .stdout(contains(
            "2026-12-02 10:00  scheduled  explicit  позвонить Олегу",
        ))
        .stdout(contains(
            "2026-12-04 18:00  scheduled  explicit  купить хлеб",
        ));
    e.lh()
        .args(["reminders", "cancel", &r.id])
        .assert()
        .success()
        .stdout(contains("Напоминание отменено"));
    e.lh()
        .args(["reminders", "cancel", &r.id])
        .assert()
        .code(1)
        .stderr(contains("conflict"));
    e.lh()
        .args(["reminders", "--all"])
        .assert()
        .success()
        .stdout(contains("cancelled  explicit (user)  купить хлеб"));
    let _ = &e.daemon;
    let _ = &e.rt;
}

/// cli-reminders "No time in the text".
#[test]
fn no_time_in_the_text() {
    let e = Env::start(ON);
    e.lh()
        .args(["remind", "позвонить", "Олегу"])
        .assert()
        .code(1)
        .stderr(contains("invalid_request"));
    e.lh()
        .arg("reminders")
        .assert()
        .success()
        .stdout(contains("Напоминаний нет."));
}
