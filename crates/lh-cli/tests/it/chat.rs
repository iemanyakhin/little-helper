//! cli-chat and daemon-auth (client side) scenarios: the `lh` binary against an in-process daemon
//! whose model provider is the scripted mock server. Everything lives under a temp `LH_HOME`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use assert_cmd::Command;
use lh_models::mock::{MockServer, Reply};
use predicates::prelude::PredicateBooleanExt;
use predicates::str::contains;

fn fixture(case: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../lh-models/tests/fixtures/openai-responses")
        .join(case)
}

/// A mock model server plus a daemon over `home`, both on one runtime kept alive by the test.
struct Env {
    rt: tokio::runtime::Runtime,
    mock: MockServer,
    url: String,
    home: tempfile::TempDir,
}

impl Env {
    fn start(script: Vec<Reply>) -> Env {
        Env::start_with(script, lhd::tools::Registry::builtin())
    }

    fn start_with(script: Vec<Reply>, tools: lhd::tools::Registry) -> Env {
        Env::start_yaml(script, tools, None)
    }

    /// With this `settings.yaml` in place before the daemon starts.
    fn start_yaml(script: Vec<Reply>, tools: lhd::tools::Registry, yaml: Option<&str>) -> Env {
        let home = tempfile::tempdir().unwrap();
        let rt = tokio::runtime::Runtime::new().unwrap();
        let mock = rt.block_on(MockServer::start(script));
        let config = home.path().join("config");
        std::fs::create_dir_all(&config).unwrap();
        if let Some(y) = yaml {
            // `{home}` stands for the temp home (projects root of workspace tests)
            let y = y.replace("{home}", &home.path().display().to_string());
            std::fs::write(config.join("settings.yaml"), y).unwrap();
        }
        std::fs::write(
            config.join("providers.yaml"),
            format!(
                "mock:\n  protocol: openai-responses\n  base_url: {}\n  key: none\n",
                mock.url()
            ),
        )
        .unwrap();
        let registry = lh_models::Registry::load(&config).unwrap();
        let models =
            lh_models::Client::new(registry, Arc::new(lh_platform::secrets::MemoryStore::new()));
        let addr = rt.block_on(async {
            let d = lhd::Daemon::open(
                lhd::Options::new(home.path().join("data"), config.clone(), Arc::new(models))
                    .with_tools(tools),
            )
            .unwrap();
            let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
            let a = l.local_addr().unwrap();
            tokio::spawn(lhd::serve(l, d.router(), std::future::pending()));
            a
        });
        Env {
            rt,
            mock,
            url: format!("http://{addr}"),
            home,
        }
    }

    fn lh(&self) -> Command {
        lh_in(self.home.path(), &self.url)
    }
}

fn lh_in(home: &Path, daemon: &str) -> Command {
    let mut c = Command::cargo_bin("lh").unwrap();
    c.env("LH_HOME", home)
        .env("LH_SECRET_STORE", "memory")
        .env("LH_DAEMON", daemon)
        .env_remove(lh_proto::API_TOKEN_ENV)
        .env_remove("XDG_CONFIG_HOME");
    c
}

fn thread_id(stderr: &[u8]) -> String {
    let s = String::from_utf8_lossy(stderr);
    s.lines()
        .find_map(|l| l.strip_prefix("thread: "))
        .unwrap_or_else(|| panic!("no thread id in stderr:\n{s}"))
        .trim()
        .to_string()
}

#[test]
fn new_conversation() {
    let env = Env::start(vec![Reply::sse_file(&fixture("text.sse"))]);
    let out = env
        .lh()
        .args(["chat", "-m", "mock/gpt-test", "Привет"])
        .assert()
        .success();
    let o = out.get_output();
    assert_eq!(String::from_utf8_lossy(&o.stdout), "Привет\n");
    let id = thread_id(&o.stderr);
    assert_eq!(id.len(), 36, "uuid: {id}");
    assert_eq!(env.mock.requests().len(), 1);
}

#[test]
fn continue_a_thread() {
    let env = Env::start(vec![Reply::sse_file(&fixture("text.sse"))]);
    let out = env
        .lh()
        .args(["chat", "-m", "mock/gpt-test", "Как дела?"])
        .assert()
        .success();
    let id = thread_id(&out.get_output().stderr);
    // no -m: the default model comes from settings.yaml
    std::fs::write(
        env.home.path().join("config/settings.yaml"),
        // extraction off: this test counts model requests
        "default_model: mock/gpt-test\nmemory:\n  extract: false\n",
    )
    .unwrap();
    env.lh()
        .args(["chat", "-t", &id, "А теперь кратко"])
        .assert()
        .success()
        .stderr(contains(format!("thread: {id}")));
    let reqs = env.mock.requests();
    assert_eq!(reqs.len(), 2);
    let body = reqs[1].json().to_string();
    let q1 = body.find("Как дела?").expect("first question sent");
    let a1 = body.find("Привет").expect("first answer sent");
    let q2 = body.find("А теперь кратко").expect("follow-up sent");
    assert!(q1 < a1 && a1 < q2, "{body}");
}

#[test]
fn daemon_not_running() {
    let home = tempfile::tempdir().unwrap();
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = format!("http://{}", l.local_addr().unwrap());
    drop(l);
    for args in [
        vec!["chat", "-m", "mock/x", "hi"],
        vec!["threads"],
        vec!["thread", "show", "x"],
    ] {
        lh_in(home.path(), &dead)
            .args(&args)
            .assert()
            .code(2)
            .stderr(contains("Помощник не запущен"))
            .stderr(contains("Запустите службу: lhd"));
    }
}

#[test]
fn transcript() {
    let env = Env::start(vec![Reply::sse_file(&fixture("text.sse"))]);
    let out = env
        .lh()
        .args(["chat", "-m", "mock/gpt-test", "Скажи привет"])
        .assert()
        .success();
    let id = thread_id(&out.get_output().stderr);
    let out = env.lh().args(["thread", "show", &id]).assert().success();
    let s = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    let u = s.find("you: Скажи привет").unwrap_or_else(|| panic!("{s}"));
    let a = s
        .find("assistant (mock/gpt-test): Привет")
        .unwrap_or_else(|| panic!("{s}"));
    assert!(u < a, "{s}");
    // and `lh threads` lists it with its title
    env.lh()
        .arg("threads")
        .assert()
        .success()
        .stdout(contains(&id))
        .stdout(contains("Скажи привет"));
}

#[test]
fn failed_turn_exits_1() {
    let env = Env::start(vec![Reply::status(
        401,
        r#"{"error":{"message":"bad key","type":"invalid_request_error"}}"#,
    )]);
    env.lh()
        .args(["chat", "-m", "mock/gpt-test", "hi"])
        .assert()
        .code(1)
        .stderr(contains("Модель не пустила"))
        .stderr(contains("Подробности: [auth]"));
}

#[test]
fn cli_uses_the_token_transparently() {
    let env = Env::start(vec![]);
    env.lh().arg("threads").assert().success();
    // LH_API_TOKEN overrides the file: a wrong one is rejected …
    env.lh()
        .env(lh_proto::API_TOKEN_ENV, "0".repeat(64))
        .arg("threads")
        .assert()
        .code(1)
        .stderr(contains("unauthorized"));
    // … and the right one works from a home without the token file
    let token = std::fs::read_to_string(env.home.path().join("data/api-token")).unwrap();
    let other = tempfile::tempdir().unwrap();
    lh_in(other.path(), &env.url)
        .env(lh_proto::API_TOKEN_ENV, token.trim())
        .arg("threads")
        .assert()
        .success();
    drop(env.rt);
}

#[test]
fn tool_call_shown() {
    // the model says a sentence and calls time_now, then answers
    let env = Env::start(vec![
        Reply::sse_file(&fixture("tool_call.sse")),
        Reply::sse_file(&fixture("text.sse")),
    ]);
    let out = env
        .lh()
        .args(["chat", "-m", "mock/gpt-test", "Который час в Москве?"])
        .assert()
        .success();
    let o = out.get_output();
    let stdout = String::from_utf8_lossy(&o.stdout);
    let stderr = String::from_utf8_lossy(&o.stderr);
    assert_eq!(stdout, "Сейчас узнаю.\nПривет\n", "answer text only");
    let call = stderr
        .find("tool time_now {\"tz\":\"Europe/Moscow\"}")
        .unwrap_or_else(|| panic!("{stderr}"));
    let ok = stderr
        .find("tool time_now ok")
        .unwrap_or_else(|| panic!("{stderr}"));
    assert!(call < ok, "{stderr}");
    // the second model request carried the tool result
    let reqs = env.mock.requests();
    assert_eq!(reqs.len(), 2);
    let body = reqs[1].json().to_string();
    assert!(body.contains("function_call_output"), "{body}");
    assert!(body.contains("+03:00"), "{body}");
    // and the transcript shows the tool activity
    let id = thread_id(&o.stderr);
    env.lh()
        .args(["thread", "show", &id])
        .assert()
        .success()
        .stdout(contains("[tool time_now"))
        .stdout(contains("[time_now ok:"));
}

/// A `write` tool that records its runs.
struct NoteWrite(Arc<std::sync::atomic::AtomicUsize>);

impl lhd::tools::Tool for NoteWrite {
    fn name(&self) -> &str {
        "note_write"
    }
    fn description(&self) -> &str {
        "Save a note"
    }
    fn parameters(&self) -> serde_json::Value {
        serde_json::json!({"type": "object"})
    }
    fn risk(&self) -> lh_proto::Risk {
        lh_proto::Risk::Write
    }
    fn call<'a>(
        &'a self,
        _args: serde_json::Value,
        _ctx: &'a lhd::tools::ToolCtx,
    ) -> futures::future::BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok("saved".to_string())
        })
    }
}

#[test]
fn approve_from_another_terminal() {
    use std::io::BufRead;
    let runs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let write_call = std::fs::read_to_string(fixture("tool_call.sse"))
        .unwrap()
        .replace("time_now", "note_write");
    let env = Env::start_with(
        vec![
            Reply::sse(&write_call),
            Reply::sse_file(&fixture("text.sse")),
        ],
        lhd::tools::Registry::builtin().with(Arc::new(NoteWrite(runs.clone()))),
    );
    let mut cmd = std::process::Command::new(env!("CARGO_BIN_EXE_lh"));
    cmd.env("LH_HOME", env.home.path())
        .env("LH_SECRET_STORE", "memory")
        .env("LH_DAEMON", &env.url)
        .env_remove(lh_proto::API_TOKEN_ENV)
        .env_remove("XDG_CONFIG_HOME")
        .args(["chat", "-m", "mock/gpt-test", "Запиши заметку"])
        .stdin(std::process::Stdio::null()) // no terminal
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let stderr = child.stderr.take().unwrap();
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(stderr).lines() {
            let Ok(line) = line else { break };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut seen = Vec::new();
    let approve = loop {
        let line = rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .unwrap_or_else(|_| panic!("no `lh approve` hint; stderr so far: {seen:#?}"));
        seen.push(line.clone());
        if let Some(cmd) = line.trim().strip_prefix("run: lh approve ") {
            break cmd.to_string();
        }
    };
    let parts: Vec<&str> = approve.split_whitespace().collect();
    assert_eq!(
        parts[2], "allow|deny|allow-thread|allow-project",
        "{approve}"
    );
    assert_eq!(runs.load(std::sync::atomic::Ordering::SeqCst), 0, "waits");
    env.lh()
        .args(["approve", parts[0], parts[1], "allow"])
        .assert()
        .success()
        .stdout(contains("allow"));
    // `lh chat` continues to the final answer
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{:?}", out.status);
    assert_eq!(
        String::from_utf8_lossy(&out.stdout),
        "Сейчас узнаю.\nПривет\n"
    );
    assert_eq!(
        runs.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "tool ran"
    );
    // a second answer to the same call is refused
    env.lh()
        .args(["approve", parts[0], parts[1], "deny"])
        .assert()
        .code(1)
        .stderr(contains("not_found"));
}

const PRODUCTIVITY: &str = "default_model: mock/gpt-test\nmemory:\n  extract: false\nmodules:\n  productivity:\n    enabled: true\n";

/// composer-context "CLI refs and project".
#[test]
fn cli_refs_and_project() {
    let env = Env::start_yaml(
        vec![Reply::sse_file(&fixture("text.sse"))],
        lhd::tools::Registry::builtin(),
        Some(PRODUCTIVITY),
    );
    let token = std::fs::read_to_string(env.home.path().join("data/api-token")).unwrap();
    let d = lh_client::Daemon::new(&env.url, Some(token.trim().to_string()));
    let fid = env.rt.block_on(async {
        d.post::<serde_json::Value>(
            "/v1/projects",
            &serde_json::json!({"outcome": "Запустить сайт"}),
        )
        .await
        .unwrap();
        let f: serde_json::Value = d
            .post(
                "/v1/memory/facts",
                &serde_json::json!({"text": "Сайт делаем на Astro"}),
            )
            .await
            .unwrap();
        f["id"].as_str().unwrap().to_string()
    });
    let out = env
        .lh()
        .args([
            "chat",
            "--project",
            "сайт",
            "--ref",
            &format!("fact:{fid}"),
            "что дальше?",
        ])
        .assert()
        .success()
        .stderr(contains("project: Запустить сайт"));
    let id = thread_id(&out.get_output().stderr);
    let body = env.mock.requests()[0].json().to_string();
    assert!(body.contains("Проект: Запустить сайт"), "{body}");
    assert!(body.contains("Сайт делаем на Astro"), "{body}");
    assert!(
        body.contains(&format!("source=context:fact:{fid}")),
        "{body}"
    );
    env.lh()
        .args(["thread", "show", &id])
        .assert()
        .success()
        .stdout(contains(format!("[context: fact:{fid}]")));
    env.lh()
        .args(["threads"])
        .assert()
        .success()
        .stdout(contains("[проект: Запустить сайт]"));
    // a bad reference never reaches the daemon
    env.lh()
        .args(["chat", "--ref", "bogus:1", "x"])
        .assert()
        .code(2);
}

/// composer-context "CLI project prefers the workspace project" (#28).
#[test]
fn cli_project_prefers_the_workspace_project() {
    let yaml = format!("{PRODUCTIVITY}projects:\n  root: \"{{home}}/Projects\"\n");
    let env = Env::start_yaml(vec![], lhd::tools::Registry::builtin(), Some(&yaml));
    let token = std::fs::read_to_string(env.home.path().join("data/api-token")).unwrap();
    let d = lh_client::Daemon::new(&env.url, Some(token.trim().to_string()));
    env.rt.block_on(async {
        for name in ["Отчёт Q4 (демо)", "Сайт", "Сайт для мамы"] {
            d.post::<serde_json::Value>("/v1/workspaces", &serde_json::json!({"name": name}))
                .await
                .unwrap();
        }
        for outcome in ["Отчёт Q4 (демо)", "Запустить рассылку"] {
            d.post::<serde_json::Value>("/v1/projects", &serde_json::json!({"outcome": outcome}))
                .await
                .unwrap();
        }
    });
    assert!(env.home.path().join("Projects/Сайт").is_dir(), "temp root");
    // the folder wins over an outcome with the same name
    let out = env
        .lh()
        .args(["chat", "/project Отчёт Q4 (демо)"])
        .assert()
        .success()
        .stdout(contains("project: Отчёт Q4 (демо)\n"));
    let id = thread_id(&out.get_output().stderr);
    let t: lh_proto::Thread = env
        .rt
        .block_on(d.get(&format!("/v1/threads/{id}")))
        .unwrap();
    assert!(t.workspace_id.is_some() && t.project_id.is_none(), "{t:?}");
    env.lh()
        .args(["threads", "--project", "Отчёт Q4 (демо)"])
        .assert()
        .success()
        .stdout(contains(&id));
    // an outcome only when no folder matches; `lh threads --project` finds it too
    let out = env
        .lh()
        .args(["chat", "/project рассыл"])
        .assert()
        .success()
        .stdout(contains(
            "project: Запустить рассылку (outcome, not a folder)",
        ));
    let id2 = thread_id(&out.get_output().stderr);
    env.lh()
        .args(["threads", "--project", "Запустить рассылку"])
        .assert()
        .success()
        .stdout(contains(&id2))
        .stdout(contains(&id).not());
    // several folders: the names are listed
    env.lh()
        .args(["chat", "-t", &id, "/project сайт для"])
        .assert()
        .success();
    env.lh()
        .args(["chat", "-t", &id, "/project йт"])
        .assert()
        .failure()
        .stderr(contains("«Сайт», «Сайт для мамы»"));
    // `-` unlinks the folder
    env.lh()
        .args(["chat", "-t", &id, "/project -"])
        .assert()
        .success()
        .stdout(contains("project: none"));
    assert!(env.mock.requests().is_empty(), "no model call");
}

/// composer-context "CLI slash capture".
#[test]
fn cli_slash_capture() {
    let env = Env::start_yaml(vec![], lhd::tools::Registry::builtin(), Some(PRODUCTIVITY));
    env.lh()
        .args(["chat", "/capture купить молоко"])
        .assert()
        .success();
    env.lh()
        .args(["inbox", "list"])
        .assert()
        .success()
        .stdout(contains("купить молоко"));
    env.lh()
        .args(["chat", "/remember Я пью кофе без сахара"])
        .assert()
        .success()
        .stdout(contains("proposed for memory"));
    let out = env
        .lh()
        .args(["chat", "/model mock/gpt-test"])
        .assert()
        .success()
        .stdout(contains("model: mock/gpt-test"));
    let id = thread_id(&out.get_output().stderr);
    env.lh()
        .args(["chat", "-t", &id, "/project Нет такого"])
        .assert()
        .failure();
    assert!(env.mock.requests().is_empty(), "no model call");
}

/// cli-chat "Organizing threads": rename, pin, archive, search, move, delete and restore.
#[test]
fn organizing_threads() {
    let env = Env::start(vec![Reply::sse_file(&fixture("text.sse"))]);
    let out = env
        .lh()
        .args(["chat", "-m", "mock/gpt-test", "Смета кухни от Олега"])
        .assert()
        .success();
    let id = thread_id(&out.get_output().stderr);
    env.lh()
        .args(["thread", "rename", &id, "Кухня:", "смета"])
        .assert()
        .success()
        .stdout(contains("Переименован: «Кухня: смета»"));
    env.lh()
        .args(["thread", "pin", &id])
        .assert()
        .success()
        .stdout(contains("Закреплён"));
    env.lh()
        .args(["threads", "--search", "ОЛЕГА"])
        .assert()
        .success()
        .stdout(contains(&id))
        .stdout(contains("📌 Кухня: смета"))
        .stdout(contains("Смета кухни от Олега"));
    env.lh()
        .args(["threads", "--project", "none", "--json"])
        .assert()
        .success()
        .stdout(contains(&id));
    env.lh()
        .args(["thread", "move", &id, "none"])
        .assert()
        .success()
        .stdout(contains("Теперь без проекта"));
    env.lh()
        .args(["thread", "archive", &id])
        .assert()
        .success()
        .stdout(contains("В архиве"));
    env.lh()
        .arg("threads")
        .assert()
        .success()
        .stdout(contains(&id).not());
    env.lh()
        .args(["threads", "--archived"])
        .assert()
        .success()
        .stdout(contains(&id));
    env.lh()
        .args(["thread", "delete", &id])
        .assert()
        .success()
        .stdout(contains("Удалён. Вернуть до"))
        .stdout(contains(format!("lh thread restore {id}")));
    env.lh().args(["thread", "show", &id]).assert().code(1);
    env.lh()
        .args(["threads", "--deleted"])
        .assert()
        .success()
        .stdout(contains(&id));
    env.lh()
        .args(["thread", "restore", &id])
        .assert()
        .success()
        .stdout(contains("Восстановлен: «Кухня: смета»"));
}
