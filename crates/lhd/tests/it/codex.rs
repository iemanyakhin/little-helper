//! Code tasks through a fake Codex app-server (spec: codex-executor; change add-codex-executor).

use crate::common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use common::Harness;
use futures::future::BoxFuture;
use lh_proto::code::CodeJob;
use lh_proto::workspaces::CreatedWorkspace;
use lhd::codex::{CodexAuth, CodexTokens};
use serde_json::{Value, json};

/// A sign-in; `FakeAuth(false)` has a token without a ChatGPT account id.
struct FakeAuth(bool);

impl CodexAuth for FakeAuth {
    fn tokens(&self) -> BoxFuture<'_, Result<CodexTokens, String>> {
        let with_account = self.0;
        Box::pin(async move {
            Ok(CodexTokens {
                access_token: "tok-1".into(),
                account_id: with_account.then(|| "acc-1".into()),
                plan: Some("plus".into()),
            })
        })
    }
}

fn script() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/codex_mock/app_server.py")
        .display()
        .to_string()
}

async fn start(auth: bool) -> Harness {
    start_with(auth.then_some(FakeAuth(true))).await
}

async fn start_with(auth: Option<FakeAuth>) -> Harness {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let home = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(home.join("config")).unwrap();
    std::fs::write(
        home.join("config/settings.yaml"),
        format!(
            "memory:\n  engine: sqlite\n  extract: false\ndefault_model: fake/m\nprojects:\n  root: \"{}\"\n",
            home.join("Projects").display()
        ),
    )
    .unwrap();
    std::fs::write(
        home.join("config/codex.yaml"),
        format!("command: python3\nargs: [\"{}\"]\n", script()),
    )
    .unwrap();
    let (model, calls) = common::fake_model();
    // Codex's own folder lives in the temp home, never the user's ~/.codex
    let codex_dir = home.join(".codex");
    common::start_opts(dir, common::test_tools, model, calls, move |o| {
        let o = o.with_codex_user_dir(codex_dir);
        match auth {
            Some(a) => o.with_codex_auth(Arc::new(a)),
            None => o,
        }
    })
    .await
}

async fn ok<T: serde::de::DeserializeOwned>(r: reqwest::Response) -> T {
    let s = r.status();
    let t = r.text().await.unwrap();
    assert!(s.is_success(), "{s}: {t}");
    serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {t}"))
}

async fn project(h: &Harness, name: &str, template: &str) -> PathBuf {
    let r = h
        .post("/v1/workspaces")
        .json(&json!({"name": name, "template": template}))
        .send()
        .await
        .unwrap();
    let w: CreatedWorkspace = ok(r).await;
    PathBuf::from(w.workspace.path)
}

async fn job_start(h: &Harness, body: Value) -> reqwest::Response {
    h.post("/v1/code/jobs").json(&body).send().await.unwrap()
}

async fn wait(h: &Harness, id: &str, pred: impl Fn(&CodeJob) -> bool) -> CodeJob {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        let j: CodeJob = ok(h.get(&format!("/v1/code/jobs/{id}")).send().await.unwrap()).await;
        if pred(&j) {
            return j;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "job never got there: {j:#?}"
        );
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

async fn decide(h: &Harness, id: &str, approval: &str, decision: &str) {
    let _: CodeJob = ok(h
        .post(&format!("/v1/code/jobs/{id}/approvals/{approval}"))
        .json(&json!({"decision": decision}))
        .send()
        .await
        .unwrap())
    .await;
}

fn log_of(h: &Harness) -> Vec<Value> {
    std::fs::read_to_string(h.home.path().join("codex.log"))
        .unwrap_or_default()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn sent<'a>(log: &'a [Value], method: &str) -> &'a Value {
    log.iter()
        .find(|m| m["method"] == method)
        .unwrap_or_else(|| panic!("no {method} in {log:#?}"))
}

fn with_log(h: &Harness) {
    with_env(h, &[], "");
}

/// The fake with a log and these environment variables (codex.yaml has no env, so the command
/// is wrapped in `env`), plus extra codex.yaml lines; the log starts empty.
fn with_env(h: &Harness, env: &[&str], extra: &str) {
    let _ = std::fs::remove_file(h.home.path().join("codex.log"));
    let vars: String = env.iter().map(|v| format!("\"{v}\", ")).collect();
    std::fs::write(
        h.config().join("codex.yaml"),
        format!(
            "command: /usr/bin/env\nargs: [\"FAKE_CODEX_LOG={}\", {vars}python3, \"{}\"]\n{extra}",
            h.home.path().join("codex.log").display(),
            script()
        ),
    )
    .unwrap();
}

fn all_sent<'a>(log: &'a [Value], method: &str) -> Vec<&'a Value> {
    log.iter().filter(|m| m["method"] == method).collect()
}

/// Scenario: A code task runs in a code project with approvals.
#[tokio::test]
async fn code_task_runs_with_approvals_and_sandbox_mapping() {
    let h = start(true).await;
    with_log(&h);
    let dir = project(&h, "app", "code").await;
    let r = job_start(
        &h,
        json!({"workspace": "app", "task": "запусти команду и создай файл"}),
    )
    .await;
    assert_eq!(r.status().as_u16(), 201);
    let j: CodeJob = ok(r).await;
    assert_eq!(
        (
            j.sandbox.as_str(),
            j.approval_policy.as_str(),
            j.network,
            j.auth.as_str()
        ),
        ("workspace-write", "on-request", false, "siwc")
    );
    let w = wait(&h, &j.id, |j| j.approvals.iter().any(|a| a.id == "cmd-1")).await;
    assert_eq!(w.status, "waiting_approval");
    assert_eq!(w.approvals[0].command.as_deref(), Some("cargo test"));
    decide(&h, &j.id, "cmd-1", "accept").await;
    wait(&h, &j.id, |j| j.approvals.iter().any(|a| a.id == "fc-1")).await;
    assert!(
        !dir.join("hello.txt").exists(),
        "nothing written before approval"
    );
    decide(&h, &j.id, "fc-1", "accept").await;
    let done = wait(&h, &j.id, |j| j.status == "completed").await;
    assert!(dir.join("hello.txt").is_file());
    assert_eq!(done.message.as_deref(), Some("Готово."));
    assert!(done.diff.as_deref().unwrap_or("").contains("+hello"));
    assert_eq!(
        (done.input_tokens, done.output_tokens),
        (Some(120), Some(30))
    );
    assert_eq!(done.model.as_deref(), Some("gpt-fake-codex"));
    let kinds: Vec<(String, String)> = done
        .events
        .iter()
        .map(|e| (e.kind.clone(), e.text.clone()))
        .collect();
    assert!(
        kinds.contains(&("command".into(), "$ cargo test → 0".into())),
        "{kinds:#?}"
    );
    assert!(
        kinds.contains(&("file_change".into(), "hello.txt".into())),
        "{kinds:#?}"
    );
    assert!(
        kinds
            .iter()
            .any(|(k, t)| k == "message" && t.contains("Смотрю проект."))
    );
    assert!(done.approvals.is_empty() && done.finished_at.is_some());
    // what the app-server was told
    let log = log_of(&h);
    let init = sent(&log, "initialize");
    assert_eq!(init["params"]["clientInfo"]["name"], "little_helper");
    assert!(init.get("jsonrpc").is_none());
    let login = sent(&log, "account/login/start");
    assert_eq!(login["params"]["type"], "chatgptAuthTokens");
    assert_eq!(login["params"]["accessToken"], "tok-1");
    assert_eq!(login["params"]["chatgptAccountId"], "acc-1");
    let ts = sent(&log, "thread/start");
    assert_eq!(ts["params"]["sandbox"], "workspace-write");
    assert_eq!(ts["params"]["approvalPolicy"], "on-request");
    assert_eq!(ts["params"]["cwd"], dir.display().to_string());
    let turn = sent(&log, "turn/start");
    let sp = &turn["params"]["sandboxPolicy"];
    assert_eq!(sp["type"], "workspaceWrite");
    assert_eq!(sp["networkAccess"], false);
    assert_eq!(sp["writableRoots"], json!([dir.display().to_string()]));
    assert_eq!(
        turn["params"]["input"][0]["text"],
        "запусти команду и создай файл"
    );
    let decisions: Vec<&Value> = log
        .iter()
        .filter(|m| m.get("result").and_then(|r| r.get("decision")).is_some())
        .collect();
    assert_eq!(decisions.len(), 2);
    assert!(
        decisions
            .iter()
            .all(|d| d["result"]["decision"] == "accept")
    );
    // the job list
    let l: lh_proto::code::CodeJobList = ok(h.get("/v1/code/jobs").send().await.unwrap()).await;
    assert_eq!(l.jobs.len(), 1);
}

/// Scenario: Declined commands and read-only jobs.
#[tokio::test]
async fn declined_command_and_read_only_sandbox() {
    let h = start(true).await;
    with_log(&h);
    project(&h, "app", "code").await;
    let j: CodeJob = ok(job_start(
        &h,
        json!({"workspace": "app", "task": "запусти команду", "read_only": true}),
    )
    .await)
    .await;
    assert_eq!(j.sandbox, "read-only");
    wait(&h, &j.id, |j| !j.approvals.is_empty()).await;
    let r = h
        .post(&format!("/v1/code/jobs/{}/approvals/cmd-1", j.id))
        .json(&json!({"decision": "maybe"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 400);
    decide(&h, &j.id, "cmd-1", "decline").await;
    let done = wait(&h, &j.id, |j| j.status == "completed").await;
    assert!(
        done.events
            .iter()
            .any(|e| e.text.contains("Команда отклонена (decline)")),
        "{:#?}",
        done.events
    );
    let log = log_of(&h);
    assert_eq!(sent(&log, "thread/start")["params"]["sandbox"], "read-only");
    assert_eq!(
        sent(&log, "turn/start")["params"]["sandboxPolicy"],
        json!({"type": "readOnly", "networkAccess": false})
    );
}

/// Scenario: Streamed text reaches pollers that follow with `after` (#25).
#[tokio::test]
async fn streamed_text_reaches_pollers_that_follow_with_after() {
    let h = start(true).await;
    project(&h, "app", "code").await;
    let j: CodeJob =
        ok(job_start(&h, json!({"workspace": "app", "task": "ответь по частям"})).await).await;
    // follow as `lh code` does: only events after the last seq seen
    let mut after = 0u64;
    let mut latest = String::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        let p: CodeJob = ok(h
            .get(&format!("/v1/code/jobs/{}?after={after}", j.id))
            .send()
            .await
            .unwrap())
        .await;
        for e in &p.events {
            assert!(e.seq > after, "{:#?}", p.events);
            after = after.max(e.seq);
            if e.kind == "message" {
                latest = e.text.clone();
            }
        }
        if p.finished_at.is_some() {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "never finished");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(
        latest,
        "Смотрю проект. Добавил в README раздел «Назначение». В нём описал проект до самого конца."
    );
}

/// Scenario: Token refresh and stopping a task.
#[tokio::test]
async fn token_refresh_and_stop() {
    let h = start(true).await;
    with_log(&h);
    project(&h, "app", "code").await;
    let j: CodeJob =
        ok(job_start(&h, json!({"workspace": "app", "task": "refresh и долго"})).await).await;
    wait(&h, &j.id, |j| {
        j.events.iter().any(|e| e.text.contains("refresh: ok"))
    })
    .await;
    // a second task in the same project waits for this one
    let r = job_start(&h, json!({"workspace": "app", "task": "ещё"})).await;
    assert_eq!(r.status().as_u16(), 409);
    let _: CodeJob = ok(h
        .post(&format!("/v1/code/jobs/{}/stop", j.id))
        .send()
        .await
        .unwrap())
    .await;
    let done = wait(&h, &j.id, |j| j.finished_at.is_some()).await;
    assert_eq!(done.status, "interrupted");
    let log = log_of(&h);
    let refreshed = log
        .iter()
        .find(|m| m.get("result").and_then(|r| r.get("accessToken")).is_some())
        .expect("refresh answered");
    assert_eq!(refreshed["result"]["chatgptAccountId"], "acc-1");
    assert!(log.iter().any(|m| m["method"] == "turn/interrupt"));
}

/// Scenario: Code tasks are refused outside code projects and without a way to sign in.
#[tokio::test]
async fn refusals_and_failures() {
    let h = start(true).await;
    project(&h, "docs", "general").await;
    let code = |r: reqwest::Response| async move {
        let s = r.status().as_u16();
        let t = r.text().await.unwrap();
        (s, t)
    };
    let (s, t) = code(job_start(&h, json!({"workspace": "docs", "task": "x"})).await).await;
    assert_eq!(s, 400);
    assert!(t.contains("only in code projects"), "{t}");
    let (s, _) = code(job_start(&h, json!({"workspace": "nope", "task": "x"})).await).await;
    assert_eq!(s, 404);
    let dir = project(&h, "app", "code").await;
    let (s, _) = code(job_start(&h, json!({"workspace": "app", "task": "  "})).await).await;
    assert_eq!(s, 400);
    // the ChatGPT plan limited to interactive turns
    std::fs::write(
        h.config().join("policy.yaml"),
        "keys:\n  chatgpt: interactive\n",
    )
    .unwrap();
    let (s, t) = code(job_start(&h, json!({"workspace": "app", "task": "x"})).await).await;
    assert_eq!(s, 400);
    assert!(t.contains("agent work"), "{t}");
    std::fs::remove_file(h.config().join("policy.yaml")).unwrap();
    // a local-only project never goes to Codex
    let m = dir.join(".lh/project.yaml");
    let text = std::fs::read_to_string(&m).unwrap();
    std::fs::write(&m, text.replace("privacy: normal", "privacy: local-only")).unwrap();
    let (s, t) = code(job_start(&h, json!({"workspace": "app", "task": "x"})).await).await;
    assert_eq!(s, 400);
    assert!(t.contains("local-only"), "{t}");
    std::fs::write(&m, text).unwrap();
    // a failing turn and a missing program
    let j: CodeJob = ok(job_start(&h, json!({"workspace": "app", "task": "сломай"})).await).await;
    let done = wait(&h, &j.id, |j| j.finished_at.is_some()).await;
    assert_eq!(done.status, "failed");
    assert_eq!(done.error.as_deref(), Some("модель недоступна"));
    std::fs::write(h.config().join("codex.yaml"), "command: /no/such/codex\n").unwrap();
    let j: CodeJob = ok(job_start(&h, json!({"workspace": "app", "task": "x"})).await).await;
    let done = wait(&h, &j.id, |j| j.finished_at.is_some()).await;
    assert_eq!(done.status, "failed");
    assert!(done.error.unwrap().contains("cannot start Codex"));

    // without a sign-in
    let h = start(false).await;
    project(&h, "app", "code").await;
    let (s, t) = code(job_start(&h, json!({"workspace": "app", "task": "x"})).await).await;
    assert_eq!(s, 503);
    assert!(t.contains("lh login chatgpt"), "{t}");
}

/// Scenario: A sign-in without an account id falls back to Codex's own login.
#[tokio::test]
async fn sign_in_without_account_id_falls_back_to_codex_login() {
    let h = start_with(Some(FakeAuth(false))).await;
    with_log(&h);
    project(&h, "app", "code").await;
    let codex_dir = h.home.path().join(".codex");
    std::fs::create_dir_all(&codex_dir).unwrap();
    std::fs::write(codex_dir.join("auth.json"), "{}").unwrap();
    let r = job_start(&h, json!({"workspace": "app", "task": "x"})).await;
    assert_eq!(r.status().as_u16(), 201);
    let j: CodeJob = ok(r).await;
    assert_eq!(j.auth, "codex");
    let done = wait(&h, &j.id, |j| j.finished_at.is_some()).await;
    assert_eq!(done.status, "completed", "{done:#?}");
    let notice: Vec<&str> = done
        .events
        .iter()
        .filter(|e| e.text.contains("Codex's own login"))
        .map(|e| e.text.as_str())
        .collect();
    assert_eq!(notice.len(), 1, "{:#?}", done.events);
    assert!(notice[0].contains("no account id"), "{notice:?}");
    // Codex's own login: no login with tokens, no private CODEX_HOME
    let log = log_of(&h);
    assert!(all_sent(&log, "account/login/start").is_empty(), "{log:#?}");
    assert!(!h.home.path().join("data/codex-home").exists());

    // an explicit `auth: siwc` stays strict
    with_env(&h, &[], "auth: siwc\n");
    let r = job_start(&h, json!({"workspace": "app", "task": "x"})).await;
    assert_eq!(r.status().as_u16(), 503);
    assert!(r.text().await.unwrap().contains("no account id"));

    // without Codex's own login there is nothing to fall back to
    with_log(&h);
    std::fs::remove_file(codex_dir.join("auth.json")).unwrap();
    let r = job_start(&h, json!({"workspace": "app", "task": "x"})).await;
    assert_eq!(r.status().as_u16(), 503);
    assert!(r.text().await.unwrap().contains("auth: codex"));
}

/// Scenarios: Models Codex does not offer to the account are avoided; A model the account cannot
/// use is retried once and remembered.
#[tokio::test]
async fn unsupported_models_are_avoided_and_retried_once() {
    let h = start(true).await;
    project(&h, "app", "code").await;
    let run = |body: Value| {
        let h = &h;
        async move {
            let j: CodeJob = ok(job_start(h, body).await).await;
            wait(h, &j.id, |j| j.finished_at.is_some()).await
        }
    };
    let models_sent = |h: &Harness| -> Vec<Value> {
        all_sent(&log_of(h), "thread/start")
            .iter()
            .map(|m| m["params"]["model"].clone())
            .collect()
    };

    // no model: Codex's configured model is used when Codex offers it
    with_env(&h, &["FAKE_CODEX_CONFIG_MODEL=gpt-fake-mini"], "");
    let done = run(json!({"workspace": "app", "task": "x"})).await;
    assert_eq!(done.status, "completed");
    assert_eq!(done.model.as_deref(), Some("gpt-fake-mini"));
    assert_eq!(models_sent(&h), vec![Value::Null]);

    // no model, and the configured one is not offered: Codex's default from model/list
    with_env(&h, &["FAKE_CODEX_CONFIG_MODEL=gpt-5.5"], "");
    let done = run(json!({"workspace": "app", "task": "x"})).await;
    assert_eq!(done.status, "completed", "{done:#?}");
    assert_eq!(done.model.as_deref(), Some("gpt-fake-codex"));
    assert_eq!(models_sent(&h), vec![json!("gpt-fake-codex")]);
    assert!(done.events.iter().any(|e| e.text.contains("gpt-5.5")));
    let list = all_sent(&log_of(&h), "model/list")[0].clone();
    assert_eq!(list["params"]["includeHidden"], true);

    // a hidden model may be asked for by name
    with_env(&h, &[], "");
    let done = run(json!({"workspace": "app", "task": "x", "model": "gpt-fake-hidden"})).await;
    assert_eq!(done.model.as_deref(), Some("gpt-fake-hidden"));

    // a listed model the account cannot use: the turn fails, one retry with the default
    with_env(&h, &["FAKE_CODEX_UNSUPPORTED=gpt-fake-mini"], "");
    let done = run(json!({"workspace": "app", "task": "x", "model": "gpt-fake-mini"})).await;
    assert_eq!(done.status, "completed", "{done:#?}");
    assert_eq!(done.error, None);
    assert_eq!(done.model.as_deref(), Some("gpt-fake-codex"));
    assert_eq!(
        models_sent(&h),
        vec![json!("gpt-fake-mini"), json!("gpt-fake-codex")]
    );
    assert!(
        done.events
            .iter()
            .any(|e| e.text.contains("retrying with gpt-fake-codex"))
    );
    // ...and it is remembered: the next job does not try it
    with_env(&h, &["FAKE_CODEX_UNSUPPORTED=gpt-fake-mini"], "");
    let done = run(json!({"workspace": "app", "task": "x", "model": "gpt-fake-mini"})).await;
    assert_eq!(done.status, "completed");
    assert_eq!(models_sent(&h), vec![json!("gpt-fake-codex")]);

    // without model/list: a refused model is dropped once so Codex uses its default
    with_env(
        &h,
        &["FAKE_CODEX_NO_MODEL_LIST=1", "FAKE_CODEX_UNSUPPORTED=gpt-x"],
        "",
    );
    let done = run(json!({"workspace": "app", "task": "x", "model": "gpt-x"})).await;
    assert_eq!(done.status, "completed", "{done:#?}");
    assert_eq!(models_sent(&h), vec![json!("gpt-x"), Value::Null]);
    // ...but a refused configured default has no alternative: the job fails, no loop
    with_env(
        &h,
        &[
            "FAKE_CODEX_NO_MODEL_LIST=1",
            "FAKE_CODEX_CONFIG_MODEL=gpt-y",
            "FAKE_CODEX_UNSUPPORTED=gpt-y",
        ],
        "",
    );
    let done = run(json!({"workspace": "app", "task": "x"})).await;
    assert_eq!(done.status, "failed");
    assert!(done.error.unwrap().contains("not supported"));
    assert_eq!(models_sent(&h), vec![Value::Null]);
}
