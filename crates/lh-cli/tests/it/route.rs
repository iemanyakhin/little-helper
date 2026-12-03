//! cli-routing scenarios: `lh route explain|status` against an in-process daemon.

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

    fn is_local(&self, model: &str) -> bool {
        model.starts_with("local/")
    }
}

/// cli-routing "Explain a routing decision".
#[test]
fn route_explain_and_status() {
    let home = tempfile::tempdir().unwrap();
    let rt = tokio::runtime::Runtime::new().unwrap();
    let config = home.path().join("config");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join("settings.yaml"),
        "memory:\n  engine: sqlite\n  extract: false\ndefault_model: kimi-code/k\n",
    )
    .unwrap();
    std::fs::write(
        config.join("policy.yaml"),
        "classes:\n  deep: [openai/x]\n  fast: [local/q]\nkeys:\n  kimi-code: interactive\nbudget:\n  daily_usd: 1\n",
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
    let lh = || {
        let mut c = Command::cargo_bin("lh").unwrap();
        c.env("LH_HOME", home.path())
            .env("LH_SECRET_STORE", "memory")
            .env("LH_DAEMON", format!("http://{addr}"))
            .env_remove(lh_proto::API_TOKEN_ENV)
            .env_remove("XDG_CONFIG_HOME");
        c
    };
    lh().args(["route", "explain", "Почини баг в парсере"])
        .assert()
        .success()
        .stdout(contains("Модель: openai/x (класс deep)"))
        .stdout(contains("задача: task code → class deep"));
    lh().args([
        "route",
        "explain",
        "brief",
        "--origin",
        "background",
        "--model",
        "kimi-code/k",
    ])
    .assert()
    .success()
    .stdout(contains("Модель: local/q"))
    .stdout(contains("условия ключа"))
    .stdout(contains("вместо запрошенной"));
    lh().args([
        "route",
        "explain",
        "chat",
        "--model",
        "class:private",
        "--origin",
        "background",
    ])
    .assert()
    .code(1)
    .stdout(contains("Модель: нет"));
    lh().args(["route", "status"])
        .assert()
        .success()
        .stdout(contains("Расход: сегодня $0.0000 из $1.0000"))
        .stdout(contains("Ключ kimi-code: interactive"));
    lh().args(["route", "explain", "chat", "--origin", "never"])
        .assert()
        .failure();
}
