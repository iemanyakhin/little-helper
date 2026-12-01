//! `lh models`, `lh ask`, `lh secret` (spec: cli-models). Secrets use the file-backed memory
//! store (`LH_SECRET_STORE=memory` + `LH_HOME`); model calls go to the scripted mock server.

use std::path::{Path, PathBuf};

use assert_cmd::Command;
use lh_models::mock::{MockServer, Reply};
use lh_platform::secrets::{MemoryStore, SecretStore};
use predicates::str::contains;

const TEST_KEY: &str = "sk-test-not-a-real-key-456";

fn fixture(proto: &str, case: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../lh-models/tests/fixtures")
        .join(proto)
        .join(case)
}

fn lh(home: &Path) -> Command {
    let mut c = Command::cargo_bin("lh").unwrap();
    c.env("LH_HOME", home)
        .env("LH_SECRET_STORE", "memory")
        .env_remove("XDG_CONFIG_HOME");
    c
}

fn write_config(home: &Path, yaml: &str) {
    let dir = home.join("config");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("providers.yaml"), yaml).unwrap();
}

/// A mock server living on its own runtime for the duration of the test.
fn mock(script: Vec<Reply>) -> (tokio::runtime::Runtime, MockServer) {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let m = rt.block_on(MockServer::start(script));
    (rt, m)
}

fn line_of<'a>(stdout: &'a str, id: &str) -> &'a str {
    stdout
        .lines()
        .find(|l| l.split_whitespace().next() == Some(id))
        .unwrap_or_else(|| panic!("no line for {id} in:\n{stdout}"))
}

#[test]
fn key_missing_for_a_preset() {
    let home = tempfile::tempdir().unwrap();
    let out = lh(home.path()).arg("models").assert().success();
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    let openai = line_of(&stdout, "openai");
    assert!(
        openai.contains("key: missing (keychain:openai)"),
        "{openai}"
    );
    assert!(openai.contains("openai-responses"));
    assert!(openai.contains("https://api.openai.com/v1"));
    assert!(line_of(&stdout, "ollama").contains("key: not needed"));
    for id in ["kimi", "anthropic", "openrouter"] {
        line_of(&stdout, id);
    }
}

#[test]
fn set_from_stdin() {
    let home = tempfile::tempdir().unwrap();
    let out = lh(home.path())
        .args(["secret", "set", "kimi"])
        .write_stdin("sk-test\n")
        .assert()
        .success();
    let o = out.get_output();
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    );
    assert!(!all.contains("sk-test"), "{all}");
    let store = MemoryStore::persisted(&home.path().join("secrets.test.json")).unwrap();
    assert_eq!(store.get("kimi").unwrap().as_deref(), Some("sk-test"));

    let out = lh(home.path())
        .args(["models", "--json"])
        .assert()
        .success();
    let v: serde_json::Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    let kimi = v
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "kimi")
        .unwrap();
    assert_eq!(kimi["key"], "ok");
    assert!(!String::from_utf8_lossy(&out.get_output().stdout).contains("sk-test"));

    lh(home.path())
        .args(["secret", "delete", "kimi"])
        .assert()
        .success()
        .stdout(contains("deleted"));
    let store = MemoryStore::persisted(&home.path().join("secrets.test.json")).unwrap();
    assert_eq!(store.get("kimi").unwrap(), None);
}

#[test]
fn secret_value_is_not_accepted_as_argument() {
    let home = tempfile::tempdir().unwrap();
    lh(home.path())
        .args(["secret", "set", "kimi", "sk-test"])
        .assert()
        .code(2);
}

#[test]
fn streaming_answer() {
    let (_rt, m) = mock(vec![Reply::sse_file(&fixture(
        "chat-completions",
        "text.sse",
    ))]);
    let home = tempfile::tempdir().unwrap();
    write_config(home.path(), &format!("kimi:\n  base_url: {}\n", m.url()));
    let store = MemoryStore::persisted(&home.path().join("secrets.test.json")).unwrap();
    store.set("kimi", TEST_KEY).unwrap();
    let out = lh(home.path())
        .args([
            "ask",
            "-m",
            "kimi/kimi-k3",
            "--system",
            "Ты помощник.",
            "Скажи привет",
        ])
        .assert()
        .success();
    let o = out.get_output();
    assert_eq!(String::from_utf8_lossy(&o.stdout), "Привет\n");
    assert!(String::from_utf8_lossy(&o.stderr).contains("tokens: in 12, out 5"));
    let r = &m.requests()[0];
    assert_eq!(r.json()["stream"], true);
    assert_eq!(r.json()["messages"][0]["content"], "Ты помощник.");
    assert_eq!(
        r.header("authorization"),
        Some(&*format!("Bearer {TEST_KEY}"))
    );
}

#[test]
fn missing_key() {
    let home = tempfile::tempdir().unwrap();
    lh(home.path())
        .args(["ask", "-m", "openai/gpt-6.2-astra", "привет"])
        .assert()
        .code(1)
        .stderr(contains("[auth]"))
        .stderr(contains("lh secret set openai"));
}

#[test]
fn ask_with_json_schema() {
    let (_rt, m) = mock(vec![Reply::sse_file(&fixture(
        "openai-responses",
        "structured_valid.sse",
    ))]);
    let home = tempfile::tempdir().unwrap();
    write_config(
        home.path(),
        &format!("openai:\n  base_url: {}\n  key: none\n", m.url()),
    );
    let schema = home.path().join("schema.json");
    std::fs::write(
        &schema,
        r#"{"type":"object","required":["kind"],"properties":{"kind":{"type":"string"}}}"#,
    )
    .unwrap();
    lh(home.path())
        .args(["ask", "-m", "openai/gpt-6.2-astra", "--json-schema"])
        .arg(&schema)
        .arg("Какой сегодня тип дня?")
        .assert()
        .success()
        .stdout(r#"{"kind":"weekday"}"#.to_string() + "\n");
    assert_eq!(
        m.requests()[0].json()["text"]["format"]["type"],
        "json_schema"
    );
}

#[test]
fn ask_with_invalid_config_names_file_provider_and_value() {
    let home = tempfile::tempdir().unwrap();
    write_config(home.path(), "kimi:\n  protocol: grpc-magic\n");
    lh(home.path())
        .args(["ask", "-m", "kimi/kimi-k3", "x"])
        .assert()
        .code(1)
        .stderr(contains("providers.yaml"))
        .stderr(contains("kimi"))
        .stderr(contains("grpc-magic"));
}

#[test]
fn filter_openrouter_catalog() {
    let body =
        std::fs::read_to_string(fixture("chat-completions", "openrouter_models.json")).unwrap();
    let (_rt, m) = mock(vec![Reply::status(200, &body)]);
    let home = tempfile::tempdir().unwrap();
    write_config(
        home.path(),
        &format!("openrouter:\n  base_url: {}\n", m.url()),
    );
    let out = lh(home.path())
        .args(["models", "openrouter", "--remote", "--filter", "claude"])
        .assert()
        .success();
    let stdout = String::from_utf8(out.get_output().stdout.clone()).unwrap();
    let ids: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        ids,
        ["anthropic/claude-opus-5-5", "anthropic/claude-haiku-5"]
    );
    assert_eq!(m.requests()[0].path, "/models");
    assert_eq!(
        m.requests()[0].header("x-openrouter-title"),
        Some("Little Helper")
    );
}
