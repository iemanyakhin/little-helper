//! `lh login chatgpt`, `lh logout chatgpt`, `lh accounts`, and `lh models` / `lh ask` with the
//! `chatgpt` provider (spec: chatgpt-signin). The authorization server is the mock from
//! `lh_models::mock::oauth`; the test plays the browser. Secrets use the file-backed memory store.

use std::io::{BufRead as _, BufReader, Read as _};
use std::path::Path;
use std::process::{Command as StdCommand, Stdio};

use assert_cmd::Command;
use lh_models::mock::oauth::{MockOAuth, browser_get};
use lh_models::mock::{MockServer, Reply};
use serde_json::json;

struct Env {
    _rt: tokio::runtime::Runtime,
    oauth: MockOAuth,
    home: tempfile::TempDir,
}

fn setup() -> Env {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let oauth = rt.block_on(MockOAuth::start());
    Env {
        _rt: rt,
        oauth,
        home: tempfile::tempdir().unwrap(),
    }
}

fn envs(home: &Path, oauth: &MockOAuth) -> Vec<(&'static str, String)> {
    vec![
        ("LH_HOME", home.display().to_string()),
        ("LH_SECRET_STORE", "memory".into()),
        ("LH_CHATGPT_AUTH_BASE", oauth.url()),
        ("LH_CHATGPT_CALLBACK_PORT", "0".into()),
    ]
}

fn lh(env: &Env) -> Command {
    let mut c = Command::cargo_bin("lh").unwrap();
    c.envs(envs(env.home.path(), &env.oauth))
        .env_remove("XDG_CONFIG_HOME");
    c
}

struct Run {
    ok: bool,
    code: i32,
    stdout: String,
    stderr: String,
    url: String,
    page: (u16, String),
}

/// Run `lh login chatgpt --no-browser <args>`; `browser` maps the printed URL to the callback.
fn login_with(env: &Env, args: &[&str], browser: impl FnOnce(&MockOAuth, &str) -> String) -> Run {
    let mut child = StdCommand::new(assert_cmd::cargo::cargo_bin("lh"))
        .args(["login", "chatgpt", "--no-browser"])
        .args(args)
        .envs(envs(env.home.path(), &env.oauth))
        .env_remove("XDG_CONFIG_HOME")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut stdout = String::new();
    let url = loop {
        let mut line = String::new();
        assert!(
            out.read_line(&mut line).unwrap() > 0,
            "no URL printed: {stdout}"
        );
        stdout.push_str(&line);
        if line.starts_with("http") {
            break line.trim().to_string();
        }
    };
    let page = browser_get(&browser(&env.oauth, &url));
    out.read_to_string(&mut stdout).unwrap();
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    let status = child.wait().unwrap();
    Run {
        ok: status.success(),
        code: status.code().unwrap_or(-1),
        stdout,
        stderr,
        url,
        page,
    }
}

fn login(env: &Env, args: &[&str]) -> Run {
    let r = login_with(env, args, |o, u| o.authorize(u));
    assert!(r.ok, "login failed: {}\n{}", r.stdout, r.stderr);
    r
}

fn stdout_of(c: &mut Command) -> String {
    let out = c.assert().success();
    String::from_utf8(out.get_output().stdout.clone()).unwrap()
}

fn write_config(home: &Path, yaml: &str) {
    let dir = home.join("config");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("providers.yaml"), yaml).unwrap();
}

fn api_mock(env: &Env, script: Vec<Reply>) -> MockServer {
    let m = env._rt.block_on(MockServer::start(script));
    write_config(
        env.home.path(),
        &format!("chatgpt:\n  base_url: {}\n", m.url()),
    );
    m
}

fn text_sse() -> Reply {
    Reply::sse_file(
        &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../lh-models/tests/fixtures/openai-responses/text.sse"),
    )
}

#[test]
fn printed_url() {
    let env = setup();
    let r = login(&env, &[]);
    assert!(
        r.stdout.contains("Open this URL in your browser"),
        "{}",
        r.stdout
    );
    assert!(
        r.url
            .starts_with(&format!("{}/api/accounts/authorize?", env.oauth.url()))
    );
    assert!(r.url.contains("client_id=dynamic_agent_client"));
    // The listener waited for the callback that was delivered after the URL was printed.
    assert!(r.stderr.contains("Waiting for the browser"), "{}", r.stderr);
    assert_eq!(r.page.0, 200);
    assert!(
        r.stdout
            .contains("Signed in to ChatGPT as user@example.com")
    );
}

#[test]
fn consent_declined() {
    let env = setup();
    let r = login_with(&env, &[], |o, u| o.decline(u));
    assert!(!r.ok);
    assert_eq!(r.code, 1);
    assert!(
        r.stderr.contains("ChatGPT plan use was not authorized"),
        "{}",
        r.stderr
    );
    assert!(stdout_of(lh(&env).arg("accounts")).contains("No ChatGPT accounts"));
}

#[test]
fn plan_scope_not_granted() {
    let env = setup();
    env.oauth
        .set_grant_scope("email offline_access openid profile resource.invoke");
    let r = login(&env, &[]);
    assert!(r.stdout.contains("was not authorized"), "{}", r.stdout);
    assert!(!r.stdout.contains("You're using your ChatGPT plan"));
    let accounts = stdout_of(lh(&env).arg("accounts"));
    assert!(accounts.contains("plan usage: disabled"), "{accounts}");
    let m = api_mock(&env, vec![text_sse()]);
    let out = lh(&env)
        .args(["ask", "-m", "chatgpt/gpt-test", "hi"])
        .assert()
        .failure();
    let stderr = String::from_utf8_lossy(&out.get_output().stderr).to_string();
    assert!(
        stderr.contains("[auth]") && stderr.contains("Модель не пустила"),
        "{stderr}"
    );
    assert!(stderr.contains("lh login chatgpt"), "{stderr}");
    assert!(m.requests().is_empty());
}

#[test]
fn shown_only_once() {
    let env = setup();
    let first = login(&env, &[]);
    assert!(
        first.stdout.contains("You're using your ChatGPT plan"),
        "{}",
        first.stdout
    );
    assert!(
        first
            .stdout
            .contains("Manage usage: https://chatgpt.com/settings/usage")
    );
    let second = login(&env, &[]);
    assert!(
        !second.stdout.contains("You're using your ChatGPT plan"),
        "{}",
        second.stdout
    );
    // The returning sign-in reused the issued client id.
    assert!(!second.url.contains("dynamic_agent_client"));
    assert!(
        !second.url.contains("id_token_hint"),
        "printed URL has no ID token"
    );
}

#[test]
fn no_tokens_on_disk() {
    let env = setup();
    login(&env, &[]);
    // The memory store's test file holds the record; real runs use the OS secret store.
    let store = std::fs::read_to_string(env.home.path().join("secrets.test.json")).unwrap();
    let store: serde_json::Value = serde_json::from_str(&store).unwrap();
    let (_, rec) = store.as_object().unwrap().iter().next().unwrap();
    let rec: serde_json::Value = serde_json::from_str(rec.as_str().unwrap()).unwrap();
    let tokens: Vec<String> = ["access_token", "refresh_token", "id_token"]
        .iter()
        .map(|k| rec[k].as_str().unwrap().to_string())
        .collect();
    for d in ["config", "data", "cache"] {
        let mut stack = vec![env.home.path().join(d)];
        while let Some(p) = stack.pop() {
            if p.is_dir() {
                stack.extend(std::fs::read_dir(&p).unwrap().map(|e| e.unwrap().path()));
            } else if p.is_file() {
                let text = String::from_utf8_lossy(&std::fs::read(&p).unwrap()).to_string();
                for t in &tokens {
                    assert!(
                        !text.contains(t.as_str()),
                        "{} contains a token",
                        p.display()
                    );
                }
            }
        }
    }
}

#[test]
fn revocation_unreachable() {
    let env = setup();
    login(&env, &[]);
    env.oauth
        .override_endpoint("revocation_endpoint", "http://127.0.0.1:9/revoke");
    let out = stdout_of(lh(&env).args(["logout", "chatgpt"]));
    assert!(out.contains("local tokens cleared"), "{out}");
    assert!(out.contains("Remote revocation was not confirmed"), "{out}");
    assert!(out.contains("ChatGPT Settings"), "{out}");
    let accounts = stdout_of(lh(&env).arg("accounts"));
    assert!(accounts.contains("plan usage: signed out"), "{accounts}");
}

#[test]
fn sign_out_confirmed() {
    let env = setup();
    login(&env, &[]);
    let out = stdout_of(lh(&env).args(["logout", "chatgpt"]));
    assert!(out.contains("Remote session revoked"), "{out}");
}

#[test]
fn catalog_shown() {
    let env = setup();
    login(&env, &[]);
    let body = json!({"models": [
        {"slug": "gpt-a", "display_name": "GPT A", "visibility": "list"},
        {"slug": "gpt-hidden", "display_name": "Hidden", "visibility": "hide"},
        {"slug": "gpt-b", "display_name": "GPT B", "visibility": "list"},
    ]});
    api_mock(&env, vec![Reply::status(200, &body.to_string())]);
    let out = stdout_of(lh(&env).arg("models"));
    let line = out
        .lines()
        .find(|l| l.starts_with("chatgpt"))
        .unwrap_or_else(|| panic!("{out}"));
    assert!(line.contains("signed in (user@example.com)"), "{line}");
    let a = out.find("chatgpt/gpt-a").expect("gpt-a listed");
    let b = out.find("chatgpt/gpt-b").expect("gpt-b listed");
    assert!(a < b, "server order");
    assert!(out.contains("GPT A") && out.contains("GPT B"));
    assert!(!out.contains("gpt-hidden"), "{out}");
}

#[test]
fn not_signed_in_listing() {
    let env = setup();
    let out = stdout_of(lh(&env).arg("models"));
    let line = out.lines().find(|l| l.starts_with("chatgpt")).unwrap();
    assert!(line.contains("not signed in"), "{line}");
    assert!(line.contains("lh login chatgpt"), "{line}");
}

#[test]
fn indicator_shown() {
    let env = setup();
    login(&env, &[]);
    api_mock(&env, vec![text_sse()]);
    let out = lh(&env)
        .args(["ask", "-m", "chatgpt/gpt-test", "hi"])
        .assert()
        .success();
    let o = out.get_output();
    let stderr = String::from_utf8_lossy(&o.stderr);
    assert!(stderr.contains("Using ChatGPT plan"), "{stderr}");
    assert!(stderr.contains("https://chatgpt.com/settings/usage"));
    assert!(String::from_utf8_lossy(&o.stdout).contains("Привет"));
}

#[test]
fn usage_limit_message() {
    let env = setup();
    login(&env, &[]);
    api_mock(
        &env,
        vec![Reply::status(
            429,
            r#"{"error":{"code":"subscription_sharing_usage_limit_exceeded","message":"limit"}}"#,
        )],
    );
    let out = lh(&env)
        .args(["ask", "-m", "chatgpt/gpt-test", "hi"])
        .assert()
        .failure();
    let stderr = String::from_utf8_lossy(&out.get_output().stderr).to_string();
    assert!(
        stderr.contains("[rate_limit] Usage limit reached"),
        "{stderr}"
    );
    assert!(
        stderr.contains("Manage usage: https://chatgpt.com/settings/usage"),
        "{stderr}"
    );
}

#[test]
fn two_accounts() {
    let env = setup();
    login(&env, &[]);
    env.oauth.set_user("user-sub-2", "second@example.com");
    let r = login(&env, &["--new-account"]);
    assert!(r.url.contains("client_id=dynamic_agent_client"));
    let out = stdout_of(lh(&env).arg("accounts"));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2, "{out}");
    let first = lines
        .iter()
        .find(|l| l.contains("user@example.com"))
        .unwrap();
    let second = lines
        .iter()
        .find(|l| l.contains("second@example.com"))
        .unwrap();
    assert!(
        second.starts_with('*') && second.contains("(active)"),
        "{out}"
    );
    assert!(!first.starts_with('*'), "{out}");
    assert!(first.contains("plan usage: enabled"), "{out}");
    // Switching back keeps both registrations.
    env.oauth.set_user("user-sub-1", "user@example.com");
    login(&env, &["--account", "user@example.com"]);
    let out = stdout_of(lh(&env).arg("accounts"));
    let first = out
        .lines()
        .find(|l| l.contains("user@example.com"))
        .unwrap();
    assert!(first.starts_with('*'), "{out}");
    assert_eq!(out.lines().count(), 2);
}
