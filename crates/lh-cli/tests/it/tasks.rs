//! cli-tasks scenarios: `lh actions|projects|waiting|someday|done` against an in-process
//! daemon over a temp `LH_HOME` with a fixed clock (no model calls).

use std::sync::Arc;

use assert_cmd::Command;
use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event};
use lh_proto::{NewProject, NewTask, NowAnswer, ProjectDetail, TaskItem};
use predicates::prelude::*;
use predicates::str::contains;

/// No model is needed by these commands.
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

impl Env {
    fn start() -> Env {
        let home = tempfile::tempdir().unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("settings.yaml"),
            "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\nmodules:\n  productivity:\n    enabled: true\n",
        )
        .unwrap();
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

    fn add(&self, t: NewTask) -> TaskItem {
        self.rt.block_on(self.daemon.tasks().create(t)).unwrap()
    }

    fn project(&self, outcome: &str, first: Option<&str>) -> ProjectDetail {
        self.rt
            .block_on(self.daemon.tasks().create_project(NewProject {
                outcome: outcome.into(),
                next_action: first.map(str::to_string),
                ..NewProject::default()
            }))
            .unwrap()
    }

    fn task(&self, id: &str) -> TaskItem {
        self.rt.block_on(self.daemon.tasks().get(id)).unwrap()
    }
}

fn task(title: &str, ctx: &[&str]) -> NewTask {
    NewTask {
        title: title.into(),
        contexts: ctx.iter().map(|c| c.to_string()).collect(),
        ..NewTask::default()
    }
}

/// cli-tasks "Grouped list".
#[test]
fn grouped_list() {
    let e = Env::start();
    let a = e.add(task("Позвонить Олегу", &["@телефон"]));
    let b = e.add(task("Полить цветы", &["@дом"]));
    let out = e.lh().arg("actions").assert().success();
    let s = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    let dom = s.find("@дом\n").expect(&s);
    let tel = s.find("@телефон\n").expect(&s);
    assert!(dom < tel, "{s}");
    assert!(s.contains(&format!("  {}  Полить цветы", b.id)), "{s}");
    assert!(s.contains(&format!("  {}  Позвонить Олегу", a.id)), "{s}");
}

/// cli-tasks "What now from the command line".
#[test]
fn what_now_from_the_command_line() {
    let e = Env::start();
    let mut fits = task("Позвонить Олегу", &["@телефон"]);
    fits.estimate_min = Some(10);
    fits.energy = Some("low".into());
    fits.due = Some("2026-11-30".into());
    e.add(fits);
    let mut long = task("Позвонить в банк", &["@телефон"]);
    long.estimate_min = Some(30);
    e.add(long);
    e.add(task("Написать отчёт", &["@компьютер"]));
    e.lh()
        .args([
            "actions",
            "--context",
            "@телефон",
            "--time",
            "15m",
            "--energy",
            "low",
        ])
        .assert()
        .success()
        .stdout(contains("1. "))
        .stdout(contains("Позвонить Олегу"))
        .stdout(contains(
            "overdue since 2026-11-30; context @телефон; fits 10 min",
        ))
        .stdout(contains("Позвонить в банк").not())
        .stdout(contains("Написать отчёт").not());
}

/// cli-tasks "JSON".
#[test]
fn json() {
    let e = Env::start();
    e.add(task("Позвонить Олегу", &["@телефон"]));
    let out = e
        .lh()
        .args(["actions", "--now", "--json"])
        .assert()
        .success();
    let n: NowAnswer = serde_json::from_slice(&out.get_output().stdout).unwrap();
    assert_eq!(n.total, 1);
    assert_eq!(n.actions[0].item.title, "Позвонить Олегу");
    assert_eq!(n.now, "2026-12-01T09:48:00+03:00");
}

/// cli-tasks "Stalled project marked".
#[test]
fn stalled_project_marked() {
    let e = Env::start();
    e.project("Ремонт на кухне", None);
    e.project("Отпуск", Some("Выбрать даты"));
    e.lh()
        .arg("projects")
        .assert()
        .success()
        .stdout(contains(
            "Ремонт на кухне  (следующих: 0)  ! нет следующего действия",
        ))
        .stdout(contains("Отпуск  (следующих: 1)\n"));
    e.lh()
        .env("LH_LANG", "en")
        .arg("projects")
        .assert()
        .success()
        .stdout(contains("Ремонт на кухне  (0 next)  ! no next action"));
}

/// cli-tasks "Waiting and someday".
#[test]
fn waiting_and_someday() {
    let e = Env::start();
    let mut w = task("Прислать договор", &[]);
    w.list = Some("waiting".into());
    w.waiting_on = Some("Олег".into());
    w.due = Some("2026-12-04".into());
    e.add(w);
    let mut s = task("Выучить итальянский", &[]);
    s.list = Some("someday".into());
    e.add(s);
    e.lh()
        .arg("waiting")
        .assert()
        .success()
        .stdout(contains("Олег: Прислать договор  напомнить 2026-12-04"))
        .stdout(contains("просрочено").not());
    e.lh()
        .arg("someday")
        .assert()
        .success()
        .stdout(contains("Выучить итальянский"));
}

/// cli-tasks "Done".
#[test]
fn done() {
    let e = Env::start();
    let p = e.project("Ремонт на кухне", Some("Позвонить мастеру"));
    let id = &p.items[0].id;
    e.lh()
        .args(["done", id])
        .assert()
        .success()
        .stdout(contains("Готово: Позвонить мастеру"))
        .stdout(contains(
            "У проекта «Ремонт на кухне» теперь нет следующего действия",
        ));
    assert_eq!(e.task(id).status, "done");
}

/// cli-tasks "Module off".
#[test]
fn module_off() {
    let e = Env::start();
    let it = e.add(task("Полить цветы", &["@дом"]));
    e.lh()
        .args(["module", "disable", "productivity"])
        .assert()
        .success();
    e.lh()
        .args(["done", &it.id])
        .assert()
        .code(1)
        .stderr(contains("lh module enable productivity"));
    assert_eq!(e.task(&it.id).status, "next");
    e.lh()
        .arg("actions")
        .assert()
        .success()
        .stdout(contains("Полить цветы"));
}
