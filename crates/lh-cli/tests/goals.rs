//! cli-goals scenarios: `lh goals …` against an in-process daemon over a temp `LH_HOME` with
//! a fixed clock and a model that answers every request with one analysis proposal.

use std::sync::Arc;

use assert_cmd::Command;
use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event, StopReason};
use predicates::prelude::*;
use predicates::str::contains;

/// Answers with a fixed analysis proposal.
struct ProposalModel;

const PROPOSAL: &str = r#"{"refined_title": "Пробежать полумарафон 21,1 км к маю", "alternatives": [], "deadline_phrase": "к маю", "key_results": [{"title": "Тренировки в неделю", "kind": "metric", "unit": "раз", "start": 0, "target": 3}], "obstacles": ["Усталость после работы"], "if_then": [{"if": "вечером нет сил", "then": "15 минут лёгкой пробежки"}], "checks": [{"id": "has_deadline", "ok": true, "note": null}], "next_action": {"title": "Записаться на забег", "context": "@компьютер", "estimate_min": 15, "due_phrase": "в субботу"}, "questions": []}"#;

impl lhd::ModelClient for ProposalModel {
    fn stream(&self, _req: ChatRequest) -> BoxStream<'static, Event> {
        Box::pin(futures::stream::iter(vec![
            Event::TextDelta(PROPOSAL.into()),
            Event::Done(StopReason::EndTurn),
        ]))
    }
}

struct Env {
    _rt: tokio::runtime::Runtime,
    url: String,
    home: tempfile::TempDir,
}

const ON: &str = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\ndefault_model: fake/m\nmodules:\n  productivity:\n    enabled: true\n";

impl Env {
    fn start(yaml: &str) -> Env {
        let home = tempfile::tempdir().unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("settings.yaml"), yaml).unwrap();
        // 2026-12-01T09:48 Europe/Moscow (Tuesday)
        let now = "2026-12-01T06:48:00Z"
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_microsecond();
        let addr = rt.block_on(async {
            let mut o = lhd::Options::new(
                home.path().join("data"),
                config.clone(),
                Arc::new(ProposalModel),
            );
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

    fn add(&self) -> String {
        let out = self
            .lh()
            .args([
                "goals",
                "add",
                "Пробежать полумарафон к маю",
                "--framework",
                "smart",
                "--target",
                "к маю",
                "--metric",
                "Длинная пробежка:0:21:км",
                "--json",
            ])
            .assert()
            .success();
        let v: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
        v["goal"]["id"].as_str().unwrap().to_string()
    }
}

/// cli-goals "Add, check in and list".
#[test]
fn add_check_in_and_list() {
    let e = Env::start(ON);
    let id = e.add();
    e.lh()
        .args(["goals", "checkin", &id, "12", "--note", "длинная"])
        .assert()
        .success()
        .stdout(contains("12 / 21 км"));
    e.lh().args(["goals", "list"]).assert().success().stdout(
        contains("57%")
            .and(contains("Пробежать полумарафон к маю"))
            .and(contains("SMART")),
    );
    e.lh()
        .args(["goals", "show", &id])
        .assert()
        .success()
        .stdout(contains("Вопросы рефлексии").and(contains("2026-12-04")));
    e.lh().args(["goals", "delete", &id]).assert().success();
    e.lh()
        .args(["goals", "list"])
        .assert()
        .success()
        .stdout(contains("No goals yet"));
}

/// cli-goals "Analyze from the command line".
#[test]
fn analyze_from_the_command_line() {
    let e = Env::start(ON);
    let id = e.add();
    e.lh()
        .args(["goals", "analyze", &id])
        .assert()
        .success()
        .stdout(
            contains("Следующее действие: Записаться на забег @компьютер")
                .and(contains("2026-12-05").or(contains("5 дек")))
                .and(contains("Если вечером нет сил")),
        );
    e.lh()
        .args(["goals", "accept", &id])
        .assert()
        .success()
        .stdout(contains("Тренировки в неделю").and(contains("следующее: Записаться на забег")));
    e.lh()
        .args(["actions"])
        .assert()
        .success()
        .stdout(contains("Записаться на забег"));
}

/// cli-goals "Part off".
#[test]
fn part_off() {
    let e = Env::start(&format!("{ON}    goals: false\n"));
    e.lh()
        .args(["goals", "add", "x"])
        .assert()
        .failure()
        .stderr(contains("modules.productivity.goals"));
}
