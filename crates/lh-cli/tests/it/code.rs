//! cli-code scenarios: `lh code <project> "<task>"` against an in-process daemon and the fake
//! Codex app-server of the lhd tests.

use std::sync::Arc;

use assert_cmd::Command;
use futures::future::BoxFuture;
use futures::stream::BoxStream;
use lh_models::{ChatRequest, Event};
use lhd::codex::{CodexAuth, CodexTokens};
use predicates::str::contains;

struct NoModel;

impl lhd::ModelClient for NoModel {
    fn stream(&self, _req: ChatRequest) -> BoxStream<'static, Event> {
        Box::pin(futures::stream::empty())
    }
}

struct FakeAuth;

impl CodexAuth for FakeAuth {
    fn tokens(&self) -> BoxFuture<'_, Result<CodexTokens, String>> {
        Box::pin(async {
            Ok(CodexTokens {
                access_token: "t".into(),
                account_id: Some("a".into()),
                plan: None,
            })
        })
    }
}

/// cli-code "Code task from the command line".
#[test]
fn code_task_from_the_command_line() {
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
    let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../lhd/tests/codex_mock/app_server.py");
    std::fs::write(
        config.join("codex.yaml"),
        format!("command: python3\nargs: [\"{}\"]\n", script.display()),
    )
    .unwrap();
    let addr = rt.block_on(async {
        let o = lhd::Options::new(home.path().join("data"), config.clone(), Arc::new(NoModel))
            .with_codex_auth(Arc::new(FakeAuth));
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
    lh().args(["new", "--template", "code", "app"])
        .assert()
        .success();
    lh().args(["code", "app", "запусти команду и создай файл", "--yes"])
        .assert()
        .success()
        .stdout(contains("Codex в «app»"))
        .stdout(contains("песочница workspace-write, без сети"))
        .stdout(contains(
            "Codex хочет выполнить: cargo test (запустить тесты) — разрешено (--yes)",
        ))
        .stdout(contains("$ cargo test → 0"))
        .stdout(contains("изменён: hello.txt"))
        .stdout(contains("Готово, токены 120/30."))
        .stdout(contains("+hello"));
    assert!(root.join("Projects/app/hello.txt").is_file());
    // a message streamed over several polls is printed whole, once (#25)
    let out = lh()
        .args(["code", "app", "ответь по частям"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let out = String::from_utf8(out).unwrap();
    assert!(
        out.contains(
            "Смотрю проект. Добавил в README раздел «Назначение». В нём описал проект до самого конца."
        ),
        "{out}"
    );
    assert_eq!(out.matches("Смотрю проект.").count(), 1, "{out}");
    // without a terminal and without --yes, approvals are declined
    lh().args(["code", "app", "запусти команду"])
        .assert()
        .success()
        .stdout(contains("Команда отклонена (decline)"));
    lh().args(["code", "app", "сломай"])
        .assert()
        .code(1)
        .stdout(contains("Не получилось: модель недоступна"));
    lh().args(["new", "--template", "general", "docs"])
        .assert()
        .success();
    lh().args(["code", "docs", "x"])
        .assert()
        .failure()
        .stderr(contains("only in code projects"));
}
