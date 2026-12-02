//! cli-mcp-client scenarios: `lh mcp add|list|tools|rm` against an in-process daemon and the
//! mock stdio MCP server of the lhd tests.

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

/// cli-mcp-client "MCP servers CLI round trip".
#[test]
fn mcp_servers_cli_round_trip() {
    let e = Env::start();
    e.lh()
        .args(["mcp", "list"])
        .assert()
        .success()
        .stdout(contains("MCP-серверов нет"));
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../lhd/tests/mcp_mock/stdio_server.py");
    let notes = e.home.path().join("notes.txt");
    e.lh()
        .args([
            "mcp",
            "add",
            "mock",
            "--read",
            "env_check",
            "--off",
            "slow",
            "--env",
        ])
        .arg(format!("NOTES={}", notes.display()))
        .arg("--")
        .arg("python3")
        .arg(&script)
        .assert()
        .success()
        .stdout(contains("MCP-сервер mock добавлен"))
        .stdout(contains("подключён, инструментов: 4"))
        .stdout(contains("MCP 2025-06-18, сервер mock-stdio 1.0"));
    e.lh()
        .args(["mcp", "tools", "mock"])
        .assert()
        .success()
        .stdout(contains("echo  [чтение (readOnlyHint)]"))
        .stdout(contains("write_note  [внешнее (по умолчанию)]"))
        .stdout(contains("env_check  [чтение (правило)]"))
        .stdout(contains("slow  [скрыт]"));
    e.lh()
        .args(["mcp", "add", "web", "--url", "http://example.com/mcp"])
        .assert()
        .failure()
        .stderr(contains("https://"));
    e.lh()
        .args(["mcp", "add", "x"])
        .assert()
        .code(2)
        .stderr(contains("--url"));
    e.lh()
        .args([
            "mcp",
            "add",
            "gh",
            "--disabled",
            "--bearer-secret",
            "gh-token",
            "--url",
            "https://api.example.com/mcp",
        ])
        .assert()
        .success()
        .stdout(contains("выключен"))
        .stdout(contains("lh secret set gh-token"));
    let yaml = std::fs::read_to_string(e.home.path().join("config/mcp.yaml")).unwrap();
    assert!(yaml.contains("Bearer ${secret:gh-token}"), "{yaml}");
    e.lh()
        .args(["mcp", "rm", "mock"])
        .assert()
        .success()
        .stdout(contains("удалён"));
    e.lh()
        .args(["mcp", "list", "--json"])
        .assert()
        .success()
        .stdout(contains("\"name\": \"gh\""));
    e.lh().args(["mcp", "tools", "mock"]).assert().failure();
}
