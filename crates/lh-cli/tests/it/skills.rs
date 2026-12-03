//! cli-skills scenarios: `lh skills list|add|show|rm` against an in-process daemon over a temp
//! `LH_HOME` (no model).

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
            "memory:\n  engine: sqlite\n  extract: false\n",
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

/// cli-skills "Skills CLI round trip".
#[test]
fn skills_cli_round_trip() {
    let e = Env::start();
    e.lh()
        .args(["skills", "list"])
        .assert()
        .success()
        .stdout(contains("Навыков нет"));
    let src = e.home.path().join("src");
    let d = src.join("review-coach");
    std::fs::create_dir_all(d.join("scripts")).unwrap();
    std::fs::write(
        d.join("SKILL.md"),
        "---\nname: review-coach\ndescription: Coach the weekly review.\n---\nAsk questions.\n",
    )
    .unwrap();
    std::fs::write(d.join("scripts/run.sh"), "echo hi").unwrap();
    e.lh()
        .args(["skills", "add"])
        .arg(&src)
        .assert()
        .success()
        .stdout(contains("Добавлены навыки"))
        .stdout(contains("review-coach"))
        .stdout(contains("скрипты"));
    e.lh()
        .args(["skills", "list"])
        .assert()
        .success()
        .stdout(contains("review-coach  [скрипты, folder]"))
        .stdout(contains("Coach the weekly review."));
    e.lh()
        .args(["skills", "show", "review-coach"])
        .assert()
        .success()
        .stdout(contains("Файлы: SKILL.md, scripts/run.sh"))
        .stdout(contains("Ask questions."));
    // a second import without --force skips with a reason and fails
    e.lh()
        .args(["skills", "add"])
        .arg(&src)
        .assert()
        .code(1)
        .stdout(contains("already installed"));
    e.lh()
        .args(["skills", "add", "--force"])
        .arg(&src)
        .assert()
        .success();
    e.lh()
        .args(["skills", "rm", "review-coach"])
        .assert()
        .success()
        .stdout(contains("удалён"));
    e.lh()
        .args(["skills", "show", "review-coach"])
        .assert()
        .failure();
    e.lh()
        .args(["skills", "list", "--json"])
        .assert()
        .success()
        .stdout(contains("\"skills\": []"));
}
