//! Model routing end to end (spec: model-routing; change add-model-routing): budgets from the
//! journal's spend, project privacy and default model, key terms by origin, the API.

use crate::common;

use std::path::PathBuf;

use common::{Harness, is_end};
use lh_proto::EventKind;
use lh_proto::routing::{RouteDecision, RoutingView};
use lh_proto::workspaces::CreatedWorkspace;
use serde_json::{Value, json};

async fn start(settings_extra: &str, policy: Option<&str>) -> Harness {
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let home = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::create_dir_all(home.join("config")).unwrap();
    std::fs::write(
        home.join("config/settings.yaml"),
        format!(
            "memory:\n  engine: sqlite\n  extract: false\nprojects:\n  root: \"{}\"\n{settings_extra}",
            home.join("Projects").display()
        ),
    )
    .unwrap();
    if let Some(p) = policy {
        std::fs::write(home.join("config/policy.yaml"), p).unwrap();
    }
    let (model, calls) = common::fake_model();
    common::start_opts(dir, common::test_tools, model, calls, |o| o).await
}

async fn ok<T: serde::de::DeserializeOwned>(r: reqwest::Response) -> T {
    let s = r.status();
    let t = r.text().await.unwrap();
    assert!(s.is_success(), "{s}: {t}");
    serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {t}"))
}

fn turn_model(evs: &[lh_proto::ThreadEvent]) -> Vec<String> {
    evs.iter()
        .filter_map(|e| match &e.kind {
            EventKind::TurnStarted { model, .. } => Some(model.clone()),
            _ => None,
        })
        .collect()
}

async fn explain(h: &Harness, body: Value) -> RouteDecision {
    ok(h.post("/v1/route/explain")
        .json(&body)
        .send()
        .await
        .unwrap())
    .await
}

/// Scenario: Budget enforcement downgrades after the daily limit.
#[tokio::test]
async fn budget_enforcement_after_the_daily_limit() {
    // 10 input tokens per turn at 100 USD/M = 0.001 USD; the daily limit is 0.0005
    let h = start(
        "usage:\n  prices:\n    fake/pricey: {input: 100, output: 0}\n",
        Some("classes:\n  default: [fake/pricey, fake/free]\nbudget:\n  daily_usd: 0.0005\n"),
    )
    .await;
    let t = h.create().await;
    h.say(&t.id, "первый", None).await;
    let c = h.calls.next().await;
    assert_eq!(c.req.model, "fake/pricey");
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
    let v: RoutingView = ok(h.get("/v1/routing").send().await.unwrap()).await;
    assert!(v.spend.exceeded, "{:?}", v.spend);
    assert!((v.spend.today_usd - 0.001).abs() < 1e-9, "{:?}", v.spend);
    h.say(&t.id, "второй", None).await;
    let c = h.calls.next().await;
    assert_eq!(c.req.model, "fake/free");
    c.answer(&["ok"]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert_eq!(turn_model(&evs), vec!["fake/pricey", "fake/free"]);
    let v: RoutingView = ok(h.get("/v1/routing").send().await.unwrap()).await;
    assert!(
        v.recent
            .iter()
            .any(|d| d.requested == "auto" && d.steps.iter().any(|s| s.rule == "budget")),
        "{:#?}",
        v.recent
    );

    // block: an explicit priced model fails with the notice instead
    let mut p = v.policy.clone();
    p.budget.on_exceeded = Some("block".into());
    let _: RoutingView = ok(h
        .http
        .put(h.url("/v1/routing"))
        .bearer_auth(&h.token)
        .json(&p)
        .send()
        .await
        .unwrap())
    .await;
    h.say(&t.id, "третий", Some("fake/pricey")).await;
    let evs = h
        .wait_until(&t.id, |k| matches!(k, EventKind::TurnFailed { .. }))
        .await;
    let msg = evs
        .iter()
        .rev()
        .find_map(|e| match &e.kind {
            EventKind::TurnFailed { message, .. } => Some(message.clone()),
            _ => None,
        })
        .unwrap();
    assert!(msg.contains("лимит") || msg.contains("limit"), "{msg}");
}

/// Scenario: A local-only project never reaches a cloud model; the project's default model.
#[tokio::test]
async fn project_privacy_and_default_model() {
    let h = start("default_model: fake/m\n", None).await;
    let make = |name: &'static str| {
        let h = &h;
        async move {
            let r = h
                .post("/v1/workspaces")
                .json(&json!({"name": name, "template": "general"}))
                .send()
                .await
                .unwrap();
            ok::<CreatedWorkspace>(r).await
        }
    };
    let private = make("Личное").await;
    let manifest = PathBuf::from(&private.workspace.path).join(".lh/project.yaml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        &manifest,
        text.replace("privacy: normal", "privacy: local-only"),
    )
    .unwrap();
    let link = |t: String, w: String| {
        let h = &h;
        async move {
            let _: lh_proto::Thread = ok(h
                .http
                .patch(h.url(&format!("/v1/threads/{t}")))
                .bearer_auth(&h.token)
                .json(&json!({"workspace_id": w}))
                .send()
                .await
                .unwrap())
            .await;
        }
    };
    // cloud model asked in a local-only project: no local model is configured → refused
    let t = h.create().await;
    link(t.id.clone(), private.workspace.id.clone()).await;
    h.say(&t.id, "секрет", Some("fake/m")).await;
    let evs = h
        .wait_until(&t.id, |k| matches!(k, EventKind::TurnFailed { .. }))
        .await;
    assert!(format!("{evs:?}").contains("local-only"), "{evs:#?}");
    assert!(!h.calls.pending().await, "no cloud call was made");
    // with a local model in the private class it is used instead
    std::fs::write(
        h.config().join("policy.yaml"),
        "classes:\n  private: [local/q]\n",
    )
    .unwrap();
    h.say(&t.id, "секрет", Some("fake/m")).await;
    let c = h.calls.next().await;
    assert_eq!(c.req.model, "local/q");
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;

    // a project default model applies when the message and thread name none
    let other = make("Сайт").await;
    let manifest = PathBuf::from(&other.workspace.path).join(".lh/project.yaml");
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        &manifest,
        text.replace("default_model: auto", "default_model: fake/proj"),
    )
    .unwrap();
    let t = h.create().await;
    link(t.id.clone(), other.workspace.id.clone()).await;
    h.say(&t.id, "привет", None).await;
    let c = h.calls.next().await;
    assert_eq!(c.req.model, "fake/proj");
    c.answer(&["ok"]);
    let evs = h.wait_until(&t.id, is_end).await;
    assert_eq!(turn_model(&evs), vec!["fake/proj"]);
    let d = explain(&h, json!({"task": "chat", "workspace": "Сайт"})).await;
    assert_eq!(d.model.as_deref(), Some("fake/proj"));
    assert!(d.steps.iter().any(|s| s.rule == "project"));
}

/// Scenario: Subscription key terms by origin; explain and policy API.
#[tokio::test]
async fn key_terms_by_origin_and_the_api() {
    let h = start(
        "default_model: sub/m\n",
        Some("classes:\n  fast: [local/q]\nkeys:\n  sub: interactive\n"),
    )
    .await;
    // interactive turn may use the subscription key
    let t = h.create().await;
    h.say(&t.id, "привет", None).await;
    let c = h.calls.next().await;
    assert_eq!(c.req.model, "sub/m");
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
    // background work may not: the router falls back to the fast class
    let d = explain(
        &h,
        json!({"task": "brief", "origin": "background", "model": "sub/m"}),
    )
    .await;
    assert_eq!(d.model.as_deref(), Some("local/q"), "{d:#?}");
    assert!(d.downgraded && d.steps.iter().any(|s| s.rule == "terms"));
    let d = explain(
        &h,
        json!({"task": "Почини баг в парсере", "origin": "agent"}),
    )
    .await;
    assert_eq!(d.task, "code");
    assert_eq!(
        d.class.as_deref(),
        Some("fast"),
        "deep and default have no models: {d:#?}"
    );
    // explain does not add to the recent list; bad input is refused
    let v: RoutingView = ok(h.get("/v1/routing").send().await.unwrap()).await;
    assert!(v.configured);
    assert_eq!(v.task_classes["code"], "deep");
    assert_eq!(v.key_terms["sub"], "interactive");
    assert!(
        v.recent.iter().all(|d| d.origin == "interactive"),
        "{:#?}",
        v.recent
    );
    for body in [
        json!({"task": ""}),
        json!({"task": "chat", "origin": "sometimes"}),
    ] {
        let r = h
            .post("/v1/route/explain")
            .json(&body)
            .send()
            .await
            .unwrap();
        assert_eq!(r.status().as_u16(), 400);
    }
    let r = h
        .post("/v1/route/explain")
        .json(&json!({"task": "chat", "workspace": "nope"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 404);
    let r = h
        .http
        .put(h.url("/v1/routing"))
        .bearer_auth(&h.token)
        .json(&json!({"budget": {"on_exceeded": "panic"}}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 400);
    let v: RoutingView = ok(h
        .http
        .put(h.url("/v1/routing"))
        .bearer_auth(&h.token)
        .json(&json!({"budget": {"daily_usd": 3.5}, "tasks": {"chat": "strong"}}))
        .send()
        .await
        .unwrap())
    .await;
    assert_eq!(v.policy.budget.daily_usd, Some(3.5));
    assert_eq!(v.task_classes["chat"], "deep");
    let file = std::fs::read_to_string(h.config().join("policy.yaml")).unwrap();
    assert!(file.contains("daily_usd: 3.5"), "{file}");
}

/// Scenario: Without a policy and a default model, a turn asks for a model (unchanged).
#[tokio::test]
async fn no_policy_keeps_the_old_behaviour() {
    let h = start("", None).await;
    let t = h.create().await;
    let r = h
        .post(&format!("/v1/threads/{}/messages", t.id))
        .json(&json!({"text": "привет"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status().as_u16(), 400);
    // with a policy file, `auto` routes by class
    std::fs::write(
        h.config().join("policy.yaml"),
        "classes:\n  default: [fake/a]\n",
    )
    .unwrap();
    h.say(&t.id, "привет", None).await;
    let c = h.calls.next().await;
    assert_eq!(c.req.model, "fake/a");
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}
