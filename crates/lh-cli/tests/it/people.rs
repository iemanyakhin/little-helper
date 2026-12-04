//! cli-people scenarios (change add-people-v0): `lh people …` against an in-process daemon
//! over a temp `LH_HOME` with a fixed clock (no model calls).

use std::sync::Arc;

use assert_cmd::Command;
use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event};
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
}

impl Env {
    fn start() -> Env {
        let home = tempfile::tempdir().unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("settings.yaml"),
            "memory:\n  engine: sqlite\n  extract: false\ntime:\n  tz: Europe/Moscow\n",
        )
        .unwrap();
        // 2026-12-03T12:00 Europe/Moscow
        let now = "2026-12-03T09:00:00Z"
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_microsecond();
        let addr = rt.block_on(async {
            let mut o =
                lhd::Options::new(home.path().join("data"), config.clone(), Arc::new(NoModel));
            o.clock = Arc::new(move || now);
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

    fn run(&self, args: &[&str]) -> String {
        let out = self.lh().args(args).assert().success();
        String::from_utf8(out.get_output().stdout.clone()).unwrap()
    }
}

/// cli-people "Show prints the last contact".
#[test]
fn people_cli_round_trip() {
    let e = Env::start();
    e.run(&["people", "add", "Иван Петров", "--alias", "Ваня"]);
    e.run(&["people", "add", "Ванечка"]);
    e.run(&[
        "people",
        "log",
        "Ваня",
        "--kind",
        "meeting",
        "--when",
        "2026-11-20",
        "--note",
        "митап",
    ]);
    e.run(&["people", "note", "Ваня", "Ищет дизайнера"]);
    let s = e.run(&["people", "show", "Иван Петров"]);
    assert!(
        s.contains("последний контакт 13 дней назад (2026-11-20)"),
        "{s}"
    );
    assert!(
        s.contains("Ищет дизайнера") && s.contains("вручную, личное"),
        "{s}"
    );
    assert!(s.contains("2026-11-20 встреча — Иван Петров: митап"), "{s}");
    e.run(&["people", "alias", "Ванечка", "Ванюша"]);
    let s = e.run(&["people", "merge", "Иван Петров", "Ванюша"]);
    assert!(s.contains("Ванечка"), "{s}");
    let s = e.run(&["people", "list"]);
    assert_eq!(s.lines().count(), 1, "{s}");
    assert!(
        s.contains("Иван Петров 🔒") && s.contains("13 дней назад"),
        "{s}"
    );
    e.run(&["people", "split", "Ванечка"]);
    assert_eq!(e.run(&["people", "list"]).lines().count(), 2);
    e.lh()
        .args(["people", "show", "Никто"])
        .assert()
        .failure()
        .stderr(contains("not found"));
}

/// cli-people "Delete and restore a person" (change people-delete).
#[test]
fn people_rm_and_restore() {
    let e = Env::start();
    e.run(&["people", "add", "Марина Соколова"]);
    e.run(&["people", "note", "Марина Соколова", "Ищет дизайнера"]);
    let s = e.run(&["people", "rm", "Марина Соколова", "--json"]);
    let d: lh_proto::people::PersonDeleted = serde_json::from_str(&s).unwrap();
    assert_eq!(d.facts, 1);
    assert!(!e.run(&["memory", "list"]).contains("Ищет дизайнера"));
    let s = e.run(&["people", "deleted"]);
    assert!(s.contains(&d.id) && s.contains("Марина Соколова"), "{s}");
    let s = e.run(&["people", "restore", &d.id]);
    assert!(s.contains("Восстановлен: Марина Соколова"), "{s}");
    assert!(
        e.run(&["people", "show", "Марина Соколова"])
            .contains("Ищет дизайнера")
    );
    let s = e.run(&["people", "rm", "Марина Соколова"]);
    assert!(
        s.contains("Удалён: Марина Соколова") && s.contains("lh people restore"),
        "{s}"
    );
    assert!(e.run(&["people", "deleted"]).contains("Марина Соколова"));

    // --now cannot be undone: refused without a terminal unless --yes
    e.run(&["people", "add", "Олег"]);
    e.lh()
        .args(["people", "rm", "Олег", "--now"])
        .assert()
        .code(1)
        .stderr(contains("--yes"));
    assert!(e.run(&["people", "list"]).contains("Олег"));
    let s = e.run(&["people", "rm", "Олег", "--now", "--yes"]);
    assert!(s.contains("Восстановить нельзя"), "{s}");
    assert!(!e.run(&["people", "deleted"]).contains("Олег"));
}
