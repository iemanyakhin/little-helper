//! add-temporal-engine scenarios in the daemon (spec: temporal): the "now" context of model
//! calls, the time tools, the model fallback, stored time rules and the answer post-check. A
//! fixed clock (2026-12-01T09:48 Europe/Moscow, a Tuesday) and a scripted fake model; all
//! data under a temp home.

use crate::common;

use common::{Harness, is_end};
use lh_proto::{EventKind, MemoryFact};
use serde_json::{Value, json};

const M: &str = "fake/x";

async fn daemon() -> Harness {
    let home = tempfile::tempdir().unwrap();
    let config = home.path().join("config");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join("settings.yaml"),
        "default_model: fake/x\nmemory:\n  extract: false\ntime:\n  tz: Europe/Moscow\n",
    )
    .unwrap();
    let now = "2026-12-01T06:48:00Z"
        .parse::<jiff::Timestamp>()
        .unwrap()
        .as_microsecond();
    common::start_clock(home, now).await
}

async fn add_fact(h: &Harness, body: Value) -> MemoryFact {
    let r = h.post("/v1/memory/facts").json(&body).send().await.unwrap();
    assert_eq!(r.status(), 201, "{}", r.text().await.unwrap_or_default());
    r.json().await.unwrap()
}

/// Ask the fake model to call one tool, return the parsed result the model gets back.
async fn tool_result(h: &Harness, tool: &str, args: Value) -> (Value, bool) {
    let t = h.create().await;
    h.say(&t.id, "дата?", Some(M)).await;
    h.calls.next().await.call_tools(&[("c1", tool, args)]);
    let c2 = h.calls.next().await;
    let (content, is_error) = c2.result("c1");
    c2.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
    (
        serde_json::from_str(&content).unwrap_or(Value::String(content)),
        is_error,
    )
}

#[tokio::test]
async fn context_present() {
    let h = daemon().await;
    let t = h.create().await;
    h.say(&t.id, "напомни позвонить Олегу в пятницу", Some(M))
        .await;
    let c = h.calls.next().await;
    let system = c.req.system.clone().unwrap_or_default();
    for want in [
        "2026-12-01T09:48+03:00",
        "вторник",
        "неделя 49",
        "Europe/Moscow",
    ] {
        assert!(system.contains(want), "missing {want} in {system}");
    }
    // a temporal expression in the message brings the three-week calendar
    assert!(system.contains("пт 2026-12-04"), "{system}");
    assert!(system.contains("вс 2026-12-20"), "{system}");
    c.answer(&["ок"]);
    h.wait_until(&t.id, is_end).await;
    // no date in the message: the line only
    h.say(&t.id, "спасибо", Some(M)).await;
    let c = h.calls.next().await;
    let system = c.req.system.clone().unwrap_or_default();
    assert!(system.contains("2026-12-01T09:48+03:00"), "{system}");
    assert!(!system.contains("вс 2026-12-20"), "{system}");
    c.answer(&["ок"]);
    h.wait_until(&t.id, is_end).await;
}

#[tokio::test]
async fn add_business_free_duration() {
    let h = daemon().await;
    let (v, err) = tool_result(
        &h,
        "time_add",
        json!({"at": "2026-12-01T10:00:00+03:00", "days": 10, "tz": "Europe/Moscow"}),
    )
    .await;
    assert!(!err, "{v}");
    assert_eq!(v["iso"], "2026-12-11T10:00:00+03:00");
    assert_eq!(v["weekday"], "Friday");
}

#[tokio::test]
async fn time_diff_and_calendar() {
    let h = daemon().await;
    let (v, err) = tool_result(&h, "time_diff", json!({"from": "now", "to": "2026-12-31"})).await;
    assert!(!err, "{v}");
    assert_eq!(v["calendar_days"], 30);
    let (v, err) = tool_result(&h, "time_calendar", json!({"days": 7, "lang": "en"})).await;
    assert!(!err, "{v}");
    assert_eq!(v["days"][0], "2026-11-30 Monday");
    assert_eq!(v["days"][1], "2026-12-01 Tuesday (today)");
}

#[tokio::test]
async fn no_model_for_simple_phrases() {
    let h = daemon().await;
    let t = h.create().await;
    h.say(&t.id, "когда?", Some(M)).await;
    h.calls.next().await.call_tools(&[(
        "c1",
        "time_resolve",
        json!({"text": "послезавтра в полдевятого вечера"}),
    )]);
    // the next model call is the turn's own, not a fallback extraction
    let c2 = h.calls.next().await;
    assert!(
        c2.req.response_schema.is_none(),
        "an extraction call was made"
    );
    let (content, err) = c2.result("c1");
    assert!(!err, "{content}");
    let v: Value = serde_json::from_str(&content).unwrap();
    assert_eq!(v["results"][0]["value"], "2026-12-03T20:30:00+03:00");
    assert_eq!(v["results"][0]["source"], "rules");
    c2.answer(&["ок"]);
    h.wait_until(&t.id, is_end).await;
}

#[tokio::test]
async fn model_fallback() {
    let h = daemon().await;
    add_fact(
        &h,
        json!({"text": "Релиз запланирован на 10 декабря 2026", "kind": "fact"}),
    )
    .await;
    let t = h.create().await;
    h.say(&t.id, "напомни через неделю после релиза", Some(M))
        .await;
    h.calls.next().await.call_tools(&[(
        "c1",
        "time_resolve",
        json!({"text": "через неделю после релиза"}),
    )]);
    // the uncovered span goes to the model with the strict expression schema and the fact
    let x = h.calls.next().await;
    let schema = x.req.response_schema.clone().expect("structured output");
    assert_eq!(schema["additionalProperties"], json!(false));
    let prompt = x.messages().concat_text();
    assert!(
        prompt.contains("Span: через неделю после релиза"),
        "{prompt}"
    );
    assert!(
        prompt.contains("Релиз запланирован на 10 декабря 2026 [date: 2026-12-10]"),
        "{prompt}"
    );
    x.answer(&[r#"{"kind": "relative", "offset": {"years": null, "months": null, "weeks": 1, "days": null, "hours": null, "minutes": null}, "anchor": "2026-12-10", "time": null}"#]);
    // the code resolves the returned expression
    let c3 = h.calls.next().await;
    let (content, err) = c3.result("c1");
    assert!(!err, "{content}");
    let v: Value = serde_json::from_str(&content).unwrap();
    assert_eq!(v["results"][0]["value"], "2026-12-17", "{v}");
    assert_eq!(v["results"][0]["source"], "model");
    c3.answer(&["ок"]);
    h.wait_until(&t.id, is_end).await;
}

/// tune-temporal-fallback "Local turn with a cloud default model": the phrase of a local
/// conversation is not sent to the (cloud) default model.
#[tokio::test]
async fn local_turn_with_a_cloud_default_model() {
    let h = daemon().await;
    let t = h.create().await;
    h.say(&t.id, "напомни через неделю после релиза", Some("local/m"))
        .await;
    h.calls.next().await.call_tools(&[(
        "c1",
        "time_resolve",
        json!({"text": "через неделю после релиза"}),
    )]);
    let c2 = h.calls.next().await;
    assert!(
        c2.req.response_schema.is_none(),
        "an extraction request was sent to the cloud default model"
    );
    assert_eq!(c2.req.model, "local/m");
    let (content, err) = c2.result("c1");
    assert!(err, "{content}");
    assert!(
        content.contains("local model") && content.contains("expr"),
        "{content}"
    );
    c2.answer(&["ок"]);
    h.wait_until(&t.id, is_end).await;
}

/// add-model-reasoning-control: thinking models (Ollama qwen3*) answer the fallback directly.
#[tokio::test]
async fn fallback_request_disables_reasoning() {
    let h = daemon().await;
    let t = h.create().await;
    h.say(&t.id, "напомни через неделю после релиза", Some(M))
        .await;
    let c1 = h.calls.next().await;
    assert_eq!(c1.req.reasoning, None, "chat turns keep the model default");
    c1.call_tools(&[(
        "c1",
        "time_resolve",
        json!({"text": "через неделю после релиза"}),
    )]);
    let x = h.calls.next().await;
    assert!(x.req.response_schema.is_some(), "the fallback request");
    assert_eq!(x.req.reasoning, Some(lh_models::Reasoning::Off));
    x.answer(&[r#"{"kind": "relative", "offset": {"years": null, "months": null, "weeks": 1, "days": null, "hours": null, "minutes": null}, "anchor": null, "time": null}"#]);
    let c3 = h.calls.next().await;
    c3.answer(&["ок"]);
    h.wait_until(&t.id, is_end).await;
}

/// add-generation-limits: the fallback request is deterministic, short and has a deadline.
#[tokio::test]
async fn fallback_request_is_bounded() {
    let h = daemon().await;
    let t = h.create().await;
    h.say(&t.id, "напомни через неделю после релиза", Some(M))
        .await;
    let c1 = h.calls.next().await;
    assert_eq!(
        c1.req.deadline, None,
        "chat turns keep the provider defaults"
    );
    assert_eq!(c1.req.temperature, None);
    c1.call_tools(&[(
        "c1",
        "time_resolve",
        json!({"text": "через неделю после релиза"}),
    )]);
    let x = h.calls.next().await;
    assert!(x.req.response_schema.is_some(), "the fallback request");
    assert_eq!(x.req.temperature, Some(0.0));
    assert_eq!(x.req.max_tokens, Some(300));
    assert_eq!(x.req.deadline, Some(std::time::Duration::from_secs(30)));
    x.answer(&[r#"{"kind": "relative", "offset": {"years": null, "months": null, "weeks": 1, "days": null, "hours": null, "minutes": null}, "anchor": null, "time": null}"#]);
    let c3 = h.calls.next().await;
    c3.answer(&["ок"]);
    h.wait_until(&t.id, is_end).await;
}

#[tokio::test]
async fn stored_rule_reused() {
    let h = daemon().await;
    // without a rule: candidates and the markers to store the answer
    let (v, _) = tool_result(&h, "time_resolve", json!({"text": "в следующий четверг"})).await;
    let r = &v["results"][0];
    assert_eq!(r["ambiguous"].as_array().unwrap().len(), 2, "{v}");
    assert_eq!(
        r["rule_options"][1]["rule_marker"],
        "[time-rule] next-weekday=next-week"
    );
    assert!(
        r["instruction"]
            .as_str()
            .unwrap()
            .contains("memory_remember")
    );
    // the user answered once; the rule is a memory fact of kind `rule`
    add_fact(
        &h,
        json!({"text": "«Следующий четверг» — четверг следующей недели [time-rule] next-weekday=next-week", "kind": "rule"}),
    )
    .await;
    let (v, err) = tool_result(&h, "time_resolve", json!({"text": "в следующий четверг"})).await;
    assert!(!err, "{v}");
    assert_eq!(v["results"][0]["value"], "2026-12-10", "{v}");
    assert!(v["results"][0].get("ambiguous").is_none());
}

#[tokio::test]
async fn wrong_weekday_corrected() {
    let h = daemon().await;
    let t = h.create().await;
    h.say(&t.id, "когда встреча?", Some(M)).await;
    h.calls
        .next()
        .await
        .answer(&["Встреча: пятница, ", "3 декабря 2026, в 10:00."]);
    let evs = h.wait_until(&t.id, is_end).await;
    let fix = evs
        .iter()
        .find_map(|e| match &e.kind {
            EventKind::TemporalFix {
                original, fixed, ..
            } => Some((original.clone(), fixed.clone())),
            _ => None,
        })
        .expect("temporal_fix journaled");
    assert_eq!(fix.0, "пятница, 3 декабря 2026");
    assert_eq!(fix.1, "четверг, 3 декабря 2026");
    let answer = evs
        .iter()
        .find_map(|e| match &e.kind {
            EventKind::AssistantMessage { text, .. } => Some(text.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(answer, "Встреча: четверг, 3 декабря 2026, в 10:00.");
}

trait ConcatText {
    fn concat_text(&self) -> String;
}

impl ConcatText for Vec<(String, String)> {
    fn concat_text(&self) -> String {
        self.iter()
            .map(|(_, t)| t.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
}
