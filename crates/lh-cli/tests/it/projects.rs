//! cli-projects and cli-templates scenarios: `lh project …`, `lh new`, `lh template …` against
//! an in-process daemon over a temp `LH_HOME` (no model).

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
    root: std::path::PathBuf,
}

impl Env {
    fn start() -> Env {
        let home = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(home.path()).unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(
            config.join("settings.yaml"),
            format!(
                "memory:\n  engine: sqlite\n  extract: false\nprojects:\n  root: \"{}\"\n",
                root.join("Projects").display()
            ),
        )
        .unwrap();
        let addr = rt.block_on(async {
            let o = lhd::Options::new(home.path().join("data"), config.clone(), Arc::new(NoModel));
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
            root,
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

/// cli-projects "Project CLI round trip".
#[test]
fn project_cli_round_trip() {
    let e = Env::start();
    let loc = e.root.join("tmp-projects");
    e.lh()
        .args(["new", "--template", "documents", "Отчёт", "--in"])
        .arg(&loc)
        .assert()
        .success()
        .stdout(contains("Проект «Отчёт» создан"));
    let dir = loc.join("Отчёт");
    assert!(dir.join("inbox").is_dir() && dir.join("out").is_dir());
    e.lh()
        .args(["project", "list"])
        .assert()
        .success()
        .stdout(contains("Отчёт").and(contains(dir.display().to_string())));
    e.lh()
        .args(["project", "show", "Отчёт"])
        .assert()
        .success()
        .stdout(contains("Шаблон: documents").and(contains("Факты проекта")));
    e.lh()
        .args(["project", "open", "Отчёт"])
        .assert()
        .success()
        .stdout(contains(dir.display().to_string()));
    e.lh()
        .args(["project", "rm", "Отчёт"])
        .assert()
        .success()
        .stdout(contains("Папка и файлы остались"));
    assert!(dir.join("README.md").is_file());
    e.lh()
        .args(["project", "show", "Отчёт"])
        .assert()
        .code(1)
        .stderr(contains("not_found"));
}

/// cli-projects "Adopt from the CLI needs confirmation".
#[test]
fn adopt_from_the_cli_needs_confirmation() {
    let e = Env::start();
    let dir = e.root.join("existing");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("notes.txt"), "mine").unwrap();
    e.lh()
        .args(["project", "add"])
        .arg(&dir)
        .assert()
        .success()
        .stdout(contains(".lh/project.yaml").and(contains("Ничего не сделано")));
    assert!(!dir.join(".lh").exists());
    e.lh()
        .args(["project", "list"])
        .assert()
        .success()
        .stdout(contains("Проектов нет"));
    e.lh()
        .args(["project", "add", "--yes"])
        .arg(&dir)
        .assert()
        .success()
        .stdout(contains("Проект «existing» добавлен"));
    assert!(dir.join(".lh/project.yaml").is_file());
    assert_eq!(
        std::fs::read_to_string(dir.join("notes.txt")).unwrap(),
        "mine"
    );
}

/// cli-templates "Template CLI".
#[test]
fn template_cli() {
    let e = Env::start();
    e.lh().args(["template", "list"]).assert().success().stdout(
        contains("general")
            .and(contains("code"))
            .and(contains("documents"))
            .and(contains("research")),
    );
    e.lh()
        .args(["template", "show", "code"])
        .assert()
        .success()
        .stdout(contains("openspec init"));
    e.lh().args(["template", "show", "nope"]).assert().code(1);
}

use predicates::prelude::PredicateBooleanExt;

/// cli-projects "Remove a project with its memory" (change project-rm-memory): without a
/// terminal and without a flag the memory stays (and the output says so); `--forget-memory`
/// erases it.
#[test]
fn project_rm_offers_to_forget_memory() {
    let e = Env::start();
    let loc = e.root.join("tmp-projects");
    for name in ["Отчёт", "Сайт"] {
        e.lh()
            .args(["new", "--template", "documents", name, "--in"])
            .arg(&loc)
            .assert()
            .success();
    }
    let facts = |e: &Env| {
        let out = e.lh().args(["memory", "list"]).assert().success();
        String::from_utf8(out.get_output().stdout.clone())
            .unwrap()
            .lines()
            .count()
    };
    let before = facts(&e);
    e.lh()
        .args(["project", "rm", "Отчёт"])
        .assert()
        .success()
        .stdout(contains("Память проекта осталась (1 факт)"));
    assert_eq!(facts(&e), before);
    e.lh()
        .args(["project", "rm", "Сайт", "--forget-memory"])
        .assert()
        .success()
        .stdout(contains("Папка и файлы остались").and(contains("Память проекта стёрта: 1 факт.")));
    assert!(facts(&e) < before);
    assert!(loc.join("Сайт/README.md").is_file());
}
