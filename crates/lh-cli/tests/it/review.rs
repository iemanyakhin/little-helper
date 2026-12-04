//! cli-review scenarios: `lh review` against an in-process daemon over a temp `LH_HOME` with a
//! fixed clock and no model (the plain text is used).

use std::sync::Arc;

use assert_cmd::Command;
use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event};
use lh_proto::NewTask;
use lh_proto::review::Review;
use predicates::prelude::*;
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
        // Sunday 2026-12-06 18:00 Europe/Moscow
        let now = "2026-12-06T15:00:00Z"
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

    fn add(&self, title: &str, due: Option<&str>) -> String {
        self.rt
            .block_on(self.daemon.tasks().create(NewTask {
                title: title.into(),
                due: due.map(str::to_string),
                ..NewTask::default()
            }))
            .unwrap()
            .id
    }
}

/// cli-review "Start and print".
#[test]
fn start_and_print() {
    let e = Env::start(ON);
    e.add("Оплатить счёт", Some("2026-12-01"));
    e.lh()
        .arg("review")
        .assert()
        .success()
        .stdout(contains("Итоги недели, 6 декабря."))
        .stdout(contains("2. Действия: просрочено и срок на неделе"))
        .stdout(contains("• Оплатить счёт — просрочено, срок 1 декабря"))
        .stdout(contains(
            "[1] Сделано  [2] Перенести на 13 декабря  [3] Снять",
        ))
        .stdout(contains("lh review accept"));
}

/// cli-review "Continued review says so" (#26).
#[test]
fn continued_review_says_so() {
    let e = Env::start(ON);
    e.lh()
        .arg("review")
        .assert()
        .success()
        .stdout(contains("Продолжаю обзор").not());
    e.lh()
        .arg("review")
        .assert()
        .success()
        .stdout(contains("Продолжаю обзор, начатый 6 декабря"))
        .stdout(contains("lh review --fresh"));
    e.lh()
        .args(["review", "--fresh"])
        .assert()
        .success()
        .stdout(contains("Продолжаю обзор").not());
}

/// cli-review "Accept, skip, step and finish".
#[test]
fn accept_skip_step_and_finish() {
    let e = Env::start(ON);
    let id = e.add("Оплатить счёт", Some("2026-12-01"));
    e.add("Продлить полис", Some("2026-12-08"));
    e.lh().arg("review").assert().success();
    e.lh()
        .args(["review", "accept", "1"])
        .assert()
        .success()
        .stdout(contains("Принято: Оплатить счёт — Сделано"));
    let it = e.rt.block_on(e.daemon.tasks().get(&id)).unwrap();
    assert_eq!(it.status, "done");
    e.lh()
        .args(["review", "skip", "4"])
        .assert()
        .success()
        .stdout(contains("Пропущено: Продлить полис — Сделано"));
    e.lh()
        .args(["review", "step", "actions"])
        .assert()
        .success()
        .stdout(contains(
            "Шаг «Действия: просрочено и срок на неделе» пройден.",
        ));
    let out = e
        .lh()
        .args(["review", "finish", "--json"])
        .assert()
        .success();
    let r: Review = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(r.status, "done");
    assert_eq!(r.outcome.accepted, 1);
    e.lh()
        .args(["review", "finish"])
        .assert()
        .success()
        .stdout(contains("Открытого обзора нет"));
    e.lh()
        .args(["review", "list"])
        .assert()
        .success()
        .stdout(contains("done  manual  +1"));
}

/// cli-review "Needs a title".
#[test]
fn next_action_needs_a_title() {
    let e = Env::start(ON);
    e.rt.block_on(e.daemon.tasks().create_project(lh_proto::NewProject {
        outcome: "Ремонт".into(),
        ..lh_proto::NewProject::default()
    }))
    .unwrap();
    e.lh()
        .arg("review")
        .assert()
        .success()
        .stdout(contains("[1] Задать следующее действие"));
    e.lh()
        .args(["review", "accept", "1"])
        .assert()
        .code(1)
        .stderr(contains("title"));
    e.lh()
        .args(["review", "accept", "1", "--title", "Позвонить мастеру"])
        .assert()
        .success();
}

/// cli-review "Module off".
#[test]
fn module_off() {
    let e = Env::start(OFF);
    e.lh()
        .arg("review")
        .assert()
        .code(1)
        .stderr(contains("module_disabled"));
}
