//! chat-diagrams scenarios of the `diagram_data` tool and the system prompt, over HTTP with a
//! fixed clock and a scripted model.

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use lh_proto::goals::GoalDetail;
use lh_proto::{ProjectDetail, TaskItem};
use serde_json::{Value, json};

use crate::common::{Harness, is_end};

const M: &str = "fake/m";
const ON: &str = "memory:\n  engine: sqlite\n  extract: false\ntime:\n  tz: Europe/Moscow\ndefault_model: fake/m\nmodules:\n  productivity:\n    enabled: true\n";

fn at(iso_utc: &str) -> i64 {
    iso_utc.parse::<jiff::Timestamp>().unwrap().as_microsecond()
}

async fn start_at(now_us: i64) -> (Harness, Arc<AtomicI64>) {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::fs::write(home.path().join("config/settings.yaml"), ON).unwrap();
    let clock = Arc::new(AtomicI64::new(now_us));
    let c = clock.clone();
    let (model, calls) = common::fake_model();
    let h = common::start_opts(home, common::test_tools, model, calls, move |mut o| {
        o.clock = Arc::new(move || c.load(Ordering::SeqCst));
        o
    })
    .await;
    (h, clock)
}

async fn ok<T: serde::de::DeserializeOwned>(r: reqwest::Response) -> T {
    let s = r.status();
    let t = r.text().await.unwrap();
    assert!(s.is_success(), "{s}: {t}");
    serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {t}"))
}

async fn post<T: serde::de::DeserializeOwned>(h: &Harness, path: &str, body: Value) -> T {
    ok(h.post(path).json(&body).send().await.unwrap()).await
}

async fn task(h: &Harness, body: Value) -> TaskItem {
    post(h, "/v1/tasks", body).await
}

/// A project «Ремонт кухни» with a task done on 2026-11-28, one overdue (due 2026-11-27), one
/// due 2026-12-10 with a 16 h estimate, one without a due date and one someday; the clock is
/// then 2026-12-01 09:48 Moscow.
async fn kitchen(h: &Harness, clock: &AtomicI64) -> (String, Vec<TaskItem>) {
    let p: ProjectDetail = post(h, "/v1/projects", json!({"outcome": "Ремонт кухни"})).await;
    let pid = p.project.id.clone();
    let done = task(h, json!({"title": "Выбрать плитку", "project_id": pid})).await;
    let late = task(
        h,
        json!({"title": "Заказать замер", "project_id": pid, "due": "2026-11-27"}),
    )
    .await;
    let est = task(
        h,
        json!({"title": "Покрасить стены", "project_id": pid, "due": "2026-12-10", "estimate_min": 960}),
    )
    .await;
    let undated = task(h, json!({"title": "Купить лампы", "project_id": pid})).await;
    let someday = task(
        h,
        json!({"title": "Новый холодильник", "project_id": pid, "list": "someday"}),
    )
    .await;
    clock.store(at("2026-11-28T08:00:00Z"), Ordering::SeqCst);
    let r = h
        .post(&format!("/v1/tasks/{}/complete", done.id))
        .send()
        .await
        .unwrap();
    assert!(r.status().is_success());
    clock.store(at("2026-12-01T06:48:00Z"), Ordering::SeqCst);
    (pid, vec![done, late, est, undated, someday])
}

/// Run `diagram_data` with `args` through the agent; the tool result.
async fn call(h: &Harness, args: Value) -> (String, bool) {
    let t = h.create().await;
    h.say(&t.id, "нарисуй", Some(M)).await;
    let c = h.calls.next().await;
    assert!(
        c.req.tools.iter().any(|t| t.name == "diagram_data"),
        "diagram_data offered"
    );
    c.call_tools(&[("d1", "diagram_data", args)]);
    let c = h.calls.next().await;
    let r = c.result("d1");
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
    r
}

/// The JSON inside the tool result (untrusted output is wrapped in a data block).
fn data(out: &str) -> Value {
    let start = out.find('{').expect("json in the result");
    let end = out.rfind('}').unwrap();
    serde_json::from_str(&out[start..=end]).unwrap_or_else(|e| panic!("{e}: {out}"))
}

fn bar<'a>(v: &'a Value, title: &str) -> Option<&'a Value> {
    v["bars"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["title"] == title)
}

fn span(v: &Value, title: &str) -> (String, String, String) {
    let b = bar(v, title).unwrap_or_else(|| panic!("no bar {title}: {v}"));
    (
        b["start"].as_str().unwrap().into(),
        b["end"].as_str().unwrap().into(),
        b["status"].as_str().unwrap().into(),
    )
}

fn s3(a: &str, b: &str, c: &str) -> (String, String, String) {
    (a.into(), b.into(), c.into())
}

/// chat-diagrams "Gantt data for a project".
#[tokio::test]
async fn gantt_data_for_a_project() {
    let (h, clock) = start_at(at("2026-11-25T07:00:00Z")).await;
    let (pid, _) = kitchen(&h, &clock).await;
    let _: GoalDetail = post(
        &h,
        "/v1/goals",
        json!({"title": "Уютный дом", "target": "2027-05-01", "project_ids": [pid]}),
    )
    .await;
    let (out, err) = call(&h, json!({"kind": "gantt", "project": "ремонт кухни"})).await;
    assert!(!err, "{out}");
    let v = data(&out);
    assert_eq!(v["title"], "Ремонт кухни");
    assert_eq!(v["today"], "2026-12-01");
    assert_eq!(
        span(&v, "Выбрать плитку"),
        s3("2026-11-25", "2026-11-28", "done")
    );
    assert_eq!(
        span(&v, "Заказать замер"),
        s3("2026-11-27", "2026-11-27", "overdue")
    );
    assert_eq!(
        span(&v, "Покрасить стены"),
        s3("2026-12-09", "2026-12-10", "active")
    );
    assert_eq!(
        span(&v, "Купить лампы"),
        s3("2026-12-01", "2026-12-01", "planned")
    );
    assert!(bar(&v, "Новый холодильник").is_none(), "someday left out");
    let ms = v["milestones"].as_array().unwrap();
    assert_eq!(ms.len(), 1, "{ms:?}");
    assert_eq!(ms[0]["date"], "2027-05-01");
    let src = v["mermaid"].as_str().unwrap();
    assert!(src.starts_with("gantt\n"), "{src}");
    assert!(
        src.contains("Покрасить стены :active, ") && src.contains("2026-12-09, 2026-12-11"),
        "exclusive end: {src}"
    );
    assert!(src.contains(":milestone, m1, 2027-05-01, 0d"), "{src}");
    // by id
    let (out, err) = call(&h, json!({"kind": "gantt", "project": pid})).await;
    assert!(
        !err && data(&out)["bars"].as_array().unwrap().len() == 4,
        "{out}"
    );
}

/// chat-diagrams "Gantt data for a goal".
#[tokio::test]
async fn gantt_data_for_a_goal() {
    let (h, clock) = start_at(at("2026-11-25T07:00:00Z")).await;
    let (pid, _) = kitchen(&h, &clock).await;
    let g: GoalDetail = post(
        &h,
        "/v1/goals",
        json!({
            "title": "Уютный дом",
            "target": "2027-05-01",
            "project_ids": [pid],
            "key_results": [
                {"title": "Кухня готова", "kind": "milestone"},
                {"title": "Свет везде", "kind": "milestone"}
            ]
        }),
    )
    .await;
    let kr = g
        .key_results
        .iter()
        .find(|k| k.kr.title == "Свет везде")
        .unwrap();
    let _: Value = post(
        &h,
        &format!("/v1/goals/{}/checkins", g.goal.id),
        json!({"kr": kr.kr.id, "done": true}),
    )
    .await;
    let (out, err) = call(&h, json!({"kind": "gantt", "goal": "Уютный дом"})).await;
    assert!(!err, "{out}");
    let v = data(&out);
    assert_eq!(
        span(&v, "Уютный дом"),
        s3("2026-12-01", "2027-05-01", "active")
    );
    let b = bar(&v, "Покрасить стены").unwrap();
    assert_eq!(b["section"], "Ремонт кухни");
    let ms = v["milestones"].as_array().unwrap();
    let m = |t: &str| ms.iter().find(|m| m["title"] == t).unwrap().clone();
    assert_eq!(
        (
            m("Свет везде")["date"].clone(),
            m("Свет везде")["done"].clone()
        ),
        (json!("2026-12-01"), json!(true))
    );
    assert_eq!(
        (
            m("Кухня готова")["date"].clone(),
            m("Кухня готова")["done"].clone()
        ),
        (json!("2027-05-01"), json!(false))
    );
    let src = v["mermaid"].as_str().unwrap();
    assert!(src.contains("section Ремонт кухни"), "{src}");
    assert!(src.contains("Свет везде ✓ :milestone, done, "), "{src}");
}

/// chat-diagrams "Mind map of a goal".
#[tokio::test]
async fn mind_map_of_a_goal() {
    let (h, clock) = start_at(at("2026-11-25T07:00:00Z")).await;
    let (pid, _) = kitchen(&h, &clock).await;
    let _: GoalDetail = post(
        &h,
        "/v1/goals",
        json!({
            "title": "Уютный дом",
            "target": "2027-05-01",
            "project_ids": [pid],
            "key_results": [{"title": "Бюджет", "unit": "₽", "start": 0, "target": 100, "current": 40}]
        }),
    )
    .await;
    let (out, err) = call(&h, json!({"kind": "mindmap", "goal": "Уютный дом"})).await;
    assert!(!err, "{out}");
    let v = data(&out);
    assert_eq!(v["root"]["title"], "Уютный дом");
    let branches = v["root"]["children"].as_array().unwrap();
    assert_eq!(branches[0]["title"], "Ключевые результаты");
    assert_eq!(branches[0]["children"][0]["title"], "Бюджет — 40%");
    let project = branches
        .iter()
        .find(|b| b["title"] == "Ремонт кухни")
        .unwrap();
    let tasks: Vec<&str> = project["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["title"].as_str().unwrap())
        .collect();
    assert_eq!(
        tasks.len(),
        3,
        "open tasks only (no done, no someday): {tasks:?}"
    );
    let src = v["mermaid"].as_str().unwrap();
    assert!(src.starts_with("mindmap\n  root((Уютный дом))\n"), "{src}");
}

/// chat-diagrams "Unknown diagram subject".
#[tokio::test]
async fn unknown_diagram_subject() {
    let (h, _) = start_at(at("2026-12-01T06:48:00Z")).await;
    let (out, err) = call(&h, json!({"kind": "gantt", "project": "нет такого"})).await;
    assert!(err, "{out}");
    let (out, err) = call(&h, json!({"kind": "gantt", "project": "a", "goal": "b"})).await;
    assert!(err && out.contains("not both"), "{out}");
}

/// chat-diagrams "Diagram guidance in the system prompt".
#[tokio::test]
async fn diagram_guidance_in_the_system_prompt() {
    let (h, _) = start_at(at("2026-12-01T06:48:00Z")).await;
    let t = h.create().await;
    h.say(&t.id, "привет", Some(M)).await;
    let c = h.calls.next().await;
    let system = c.req.system.clone().unwrap_or_default();
    for want in ["```mermaid", "diagram_data", "never from you"] {
        assert!(system.contains(want), "{want} missing in {system}");
    }
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}
