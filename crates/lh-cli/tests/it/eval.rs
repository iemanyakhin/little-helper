//! `lh eval temporal` (spec: temporal, "Evaluation set"). Offline: rules only, and the full
//! pipeline against the scripted mock model server; `LH_HOME` is a temp dir.

use std::path::Path;

use assert_cmd::Command;
use lh_models::mock::{MockServer, Reply};
use predicates::str::contains;

fn lh(home: &Path) -> Command {
    let mut c = Command::cargo_bin("lh").unwrap();
    c.env("LH_HOME", home)
        .env("LH_SECRET_STORE", "memory")
        .env_remove("XDG_CONFIG_HOME");
    c
}

#[test]
fn pipeline_accuracy() {
    let home = tempfile::tempdir().unwrap();
    let out = lh(home.path())
        .args(["eval", "temporal", "--rules-only"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let out = String::from_utf8(out).unwrap();
    // per-category and total accuracy; the rule-covered subset is exact
    assert!(out.contains("colloquial"), "{out}");
    assert!(out.contains("dst"), "{out}");
    let subset = out
        .split("rule-covered subset")
        .nth(1)
        .expect("subset table");
    let total = subset
        .lines()
        .find(|l| l.trim_start().starts_with("total"))
        .unwrap();
    assert!(total.contains("100.0%"), "{total}");

    // a case the rules get wrong makes the run fail
    let set = home.path().join("bad.jsonl");
    std::fs::write(
        &set,
        r#"{"id": "bad", "category": "relative", "text": "завтра", "now": "2026-12-01T09:48:00+03:00", "tz": "Europe/Moscow", "expect": {"value": "2026-12-03"}}"#,
    )
    .unwrap();
    lh(home.path())
        .args(["eval", "temporal", "--rules-only", "--verbose", "--file"])
        .arg(&set)
        .assert()
        .code(1)
        .stdout(contains("bad `завтра`"))
        .stderr(contains("the rules miss cases"));
}

/// A strict structured-output answer with every field (nulls) for one expression.
fn answer(fields: &[(&str, serde_json::Value)]) -> String {
    let schema = lh_time::fallback::schema();
    let mut obj = serde_json::Map::new();
    for k in schema["properties"].as_object().unwrap().keys() {
        obj.insert(k.clone(), serde_json::Value::Null);
    }
    for (k, v) in fields {
        obj.insert(k.to_string(), v.clone());
    }
    serde_json::Value::Object(obj).to_string()
}

fn sse(content: &str) -> String {
    let chunk = |delta: serde_json::Value, finish: Option<&str>| {
        format!(
            "data: {}\n\n",
            serde_json::json!({"id": "x", "object": "chat.completion.chunk", "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]})
        )
    };
    chunk(
        serde_json::json!({"role": "assistant", "content": content}),
        None,
    ) + &chunk(serde_json::json!({}), Some("stop"))
        + "data: [DONE]\n\n"
}

#[test]
fn full_pipeline_sends_only_uncovered_cases_to_the_model() {
    // every request gets the same extraction: "a week after 2026-12-10"
    let body = answer(&[
        ("kind", serde_json::json!("relative")),
        (
            "offset",
            serde_json::json!({"years": null, "months": null, "weeks": 1, "days": null, "hours": null, "minutes": null}),
        ),
        ("anchor", serde_json::json!("2026-12-10")),
    ]);
    let rt = tokio::runtime::Runtime::new().unwrap();
    let m = rt.block_on(MockServer::start(vec![Reply::sse(&sse(&body))]));
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("config");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("providers.yaml"),
        format!(
            "mock:\n  protocol: chat-completions\n  base_url: {}\n  key: none\n",
            m.url()
        ),
    )
    .unwrap();
    let out = lh(home.path())
        .args(["eval", "temporal", "-m", "mock/x"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let out = String::from_utf8(out).unwrap();
    // 12 model cases: one pipeline request and one model-only request each
    assert!(out.contains("model requests: 24"), "{out}");
    assert_eq!(m.requests().len(), 24);
    assert!(out.contains("full pipeline: rules + mock/x"), "{out}");
    let req = m.requests()[0].json();
    assert_eq!(req["response_format"]["json_schema"]["strict"], true);
    // add-model-reasoning-control: every eval request asks for no reasoning
    assert!(
        m.requests()
            .iter()
            .all(|r| r.json()["reasoning_effort"] == "none")
    );
    // add-generation-limits: deterministic and short, like the daemon's fallback
    assert!(m.requests().iter().all(|r| {
        let b = r.json();
        b["temperature"] == 0.0 && b["max_tokens"] == lh_time::fallback::MAX_TOKENS
    }));
    assert!(out.contains("model latency: 24 answered"), "{out}");
    assert!(out.contains("timeouts 0"), "{out}");
    let prompt = req["messages"].to_string();
    assert!(
        prompt.contains("Span: через неделю после релиза"),
        "{prompt}"
    );
    assert!(
        prompt.contains("Релиз запланирован на 10 декабря 2026 [date: 2026-12-10]"),
        "{prompt}"
    );

    // --pipeline-only: one request per model case, no model-only table
    let out = lh(home.path())
        .args(["eval", "temporal", "-m", "mock/x", "--pipeline-only"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let out = String::from_utf8(out).unwrap();
    assert!(out.contains("model requests: 12"), "{out}");
    assert_eq!(m.requests().len(), 36);
    assert!(!out.contains("model only:"), "{out}");
}

/// add-generation-limits (spec: temporal, "Bounded fallback request"): a model that never
/// answers costs the deadline and counts as a miss; the run goes on.
#[test]
fn slow_model_is_a_miss_not_a_hang() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let m = rt.block_on(MockServer::start(vec![Reply::Hang]));
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("config");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("providers.yaml"),
        format!(
            "mock:\n  protocol: chat-completions\n  base_url: {}\n  key: none\n",
            m.url()
        ),
    )
    .unwrap();
    let set = home.path().join("model.jsonl");
    std::fs::write(
        &set,
        r#"{"id": "model-000", "category": "model", "lang": "ru", "text": "через неделю после релиза", "now": "2026-12-01T09:48:00+03:00", "tz": "Europe/Moscow", "facts": ["Релиз запланирован на 10 декабря 2026"], "rules": false, "expect": {"value": "2026-12-17"}}"#,
    )
    .unwrap();
    let started = std::time::Instant::now();
    let out = lh(home.path())
        .args(["eval", "temporal", "-m", "mock/x", "--pipeline-only", "-v"])
        .args(["--deadline", "0.5", "--file"])
        .arg(&set)
        .assert()
        .code(1)
        .get_output()
        .stdout
        .clone();
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
    let out = String::from_utf8(out).unwrap();
    assert!(out.contains("[timeout]"), "{out}");
    assert!(out.contains("timeouts 1 (deadline 0.5 s)"), "{out}");
    assert!(out.contains("model requests: 1"), "{out}");
}
