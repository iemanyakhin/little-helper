//! goals scenarios over HTTP with a fixed clock and a scripted model: goal operations,
//! progress and schedule, stalled goals, analysis validation and accept, reflections, module
//! part gate, events, agent tools, the brief line.

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use futures::StreamExt;
use lh_proto::EventKind;
use lh_proto::goals::{Analysis, CheckInOutcome, GoalDetail, GoalList, ReflectionOutcome};
use serde_json::{Value, json};

use common::{Harness, is_end};

const M: &str = "fake/m";

fn at(iso_utc: &str) -> i64 {
    iso_utc.parse::<jiff::Timestamp>().unwrap().as_microsecond()
}

/// 2026-12-01T09:48 Europe/Moscow (Tuesday).
fn tuesday() -> i64 {
    at("2026-12-01T06:48:00Z")
}

const ON: &str = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\ndefault_model: fake/m\nmodules:\n  productivity:\n    enabled: true\n";
const NO_MODEL: &str = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\nmodules:\n  productivity:\n    enabled: true\n";
const PART_OFF: &str = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\ndefault_model: fake/m\nmodules:\n  productivity:\n    enabled: true\n    goals: false\n";

fn home(yaml: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::fs::write(home.path().join("config/settings.yaml"), yaml).unwrap();
    home
}

async fn start_at(yaml: &str, now_us: i64) -> (Harness, Arc<AtomicI64>) {
    let clock = Arc::new(AtomicI64::new(now_us));
    let c = clock.clone();
    let (model, calls) = common::fake_model();
    let h = common::start_opts(
        home(yaml),
        common::test_tools,
        model,
        calls,
        move |mut o| {
            o.clock = Arc::new(move || c.load(Ordering::SeqCst));
            o
        },
    )
    .await;
    (h, clock)
}

async fn ok<T: serde::de::DeserializeOwned>(r: reqwest::Response) -> T {
    let s = r.status();
    let t = r.text().await.unwrap();
    assert!(s.is_success(), "{s}: {t}");
    serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {t}"))
}

async fn error_code(r: reqwest::Response) -> (u16, String) {
    let s = r.status().as_u16();
    let e: lh_proto::ApiError = r.json().await.unwrap();
    (s, e.error.code)
}

async fn post(h: &Harness, path: &str, body: Value) -> reqwest::Response {
    h.post(path).json(&body).send().await.unwrap()
}

async fn get<T: serde::de::DeserializeOwned>(h: &Harness, path: &str) -> T {
    ok(h.get(path).send().await.unwrap()).await
}

async fn half_marathon(h: &Harness) -> GoalDetail {
    ok(post(
        h,
        "/v1/goals",
        json!({
            "title": "Пробежать полумарафон к маю",
            "framework": "smart",
            "target": "к маю",
            "key_results": [{"title": "Длинная пробежка", "unit": "км", "start": 0, "target": 21}]
        }),
    )
    .await)
    .await
}

async fn checkin(h: &Harness, id: &str, body: Value) -> CheckInOutcome {
    ok(post(h, &format!("/v1/goals/{id}/checkins"), body).await).await
}

/// goals "Goal with a phrase target date".
#[tokio::test]
async fn goal_with_a_phrase_target_date() {
    let (h, _) = start_at(ON, tuesday()).await;
    let g = half_marathon(&h).await;
    assert_eq!(g.goal.status, "active");
    assert_eq!(g.goal.start_date, "2026-12-01");
    assert_eq!(
        g.goal.target.as_ref().and_then(|t| t.value.as_deref()),
        Some("2027-05-01")
    );
    assert_eq!(g.framework_title, "SMART");
    assert_eq!(g.key_results[0].percent, Some(0));
    assert!(g.progress.needs_next_action);
    // read back, patch, delete
    let again: GoalDetail = get(&h, &format!("/v1/goals/{}", g.goal.id)).await;
    assert_eq!(again.goal, g.goal);
    let p: GoalDetail = ok(h
        .http
        .patch(h.url(&format!("/v1/goals/{}", g.goal.id)))
        .bearer_auth(&h.token)
        .json(&json!({"status": "paused", "why": "здоровье"}))
        .send()
        .await
        .unwrap())
    .await;
    assert_eq!(
        (p.goal.status.as_str(), p.progress.schedule.as_str()),
        ("paused", "none")
    );
    let r = h
        .http
        .delete(h.url(&format!("/v1/goals/{}", g.goal.id)))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap();
    assert!(r.status().is_success());
    let l: GoalList = get(&h, "/v1/goals?status=all").await;
    assert!(l.goals.is_empty());
}

/// goals "Invalid goal refused".
#[tokio::test]
async fn invalid_goal_refused() {
    let (h, _) = start_at(ON, tuesday()).await;
    for body in [
        json!({"title": "x", "framework": "woop2"}),
        json!({"title": "x", "key_results": [{"title": "km"}]}),
        json!({"title": "  "}),
        json!({"title": "x", "review_rrule": "FREQ=YEARLY"}),
        json!({"title": "x", "target": "когда-нибудь потом"}),
    ] {
        let (s, code) = error_code(post(&h, "/v1/goals", body.clone()).await).await;
        assert_eq!((s, code.as_str()), (400, "invalid_request"), "{body}");
    }
}

/// goals "Behind schedule against elapsed time" and "Linear and clamped key result progress".
#[tokio::test]
async fn behind_schedule_against_elapsed_time() {
    let (h, clock) = start_at(ON, tuesday()).await;
    let g: GoalDetail = ok(post(
        &h,
        "/v1/goals",
        json!({"title": "Цель", "target": "2027-05-01",
               "key_results": [{"title": "Метрика", "start": 0, "target": 100}]}),
    )
    .await)
    .await;
    let id = g.goal.id;
    let o = checkin(&h, &id, json!({"value": 10, "note": "старт"})).await;
    assert_eq!(o.detail.progress.percent, Some(10));
    clock.store(at("2027-02-01T06:00:00Z"), Ordering::SeqCst);
    let d: GoalDetail = get(&h, &format!("/v1/goals/{id}")).await;
    assert_eq!(d.progress.expected_percent, Some(41));
    assert_eq!(d.progress.schedule, "behind");
    let o = checkin(&h, &id, json!({"kr": "метрика", "value": 40})).await;
    assert_eq!(o.detail.progress.schedule, "on_track");
    assert_eq!(o.detail.progress.trend.as_deref(), Some("up"));
    // clamped above the target
    let o = checkin(&h, &id, json!({"value": 250})).await;
    assert_eq!(o.detail.key_results[0].percent, Some(100));
    // a value is required for a metric
    let (s, _) = error_code(post(&h, &format!("/v1/goals/{id}/checkins"), json!({})).await).await;
    assert_eq!(s, 400);
}

/// goals "Stalled after days without movement" and "Goal without a next action".
#[tokio::test]
async fn stalled_after_days_without_movement() {
    let (h, clock) = start_at(ON, tuesday()).await;
    let g = half_marathon(&h).await;
    let id = g.goal.id.clone();
    clock.store(at("2026-12-09T06:00:00Z"), Ordering::SeqCst);
    let d: GoalDetail = get(&h, &format!("/v1/goals/{id}")).await;
    assert!(d.progress.stalled);
    assert_eq!(d.progress.days_without_movement, 8);
    let o = checkin(&h, &id, json!({"value": 8})).await;
    assert!(!o.detail.progress.stalled);
    // linking an open next action clears needs_next_action
    assert!(o.detail.progress.needs_next_action);
    let t: lh_proto::TaskItem =
        ok(post(&h, "/v1/tasks", json!({"title": "Записаться на забег"})).await).await;
    let p: GoalDetail = ok(h
        .http
        .patch(h.url(&format!("/v1/goals/{id}")))
        .bearer_auth(&h.token)
        .json(&json!({"next_action_id": t.id}))
        .send()
        .await
        .unwrap())
    .await;
    assert!(!p.progress.needs_next_action);
    assert_eq!(p.next_action.unwrap().title, "Записаться на забег");
}

fn proposal_json() -> String {
    json!({
        "refined_title": "Пробежать полумарафон (21,1 км) к маю",
        "alternatives": ["Пробежать 10 км без остановки к маю"],
        "deadline_phrase": "к маю",
        "key_results": [
            {"title": "Длинная пробежка", "kind": "metric", "unit": "км", "start": null, "target": 21.1},
            {"title": "Тренировки в неделю", "kind": "metric", "unit": "раз", "start": 0, "target": 3}
        ],
        "obstacles": ["Усталость после работы", "прогресс уже 40%"],
        "if_then": [{"if": "вечером нет сил", "then": "15 минут лёгкой пробежки"}],
        "checks": [{"id": "has_deadline", "ok": true, "note": null}],
        "next_action": {"title": "Записаться на забег", "context": "@компьютер", "estimate_min": 15, "due_phrase": "в субботу"},
        "questions": ["Какая сейчас самая длинная пробежка?"]
    })
    .to_string()
}

/// goals "Proposal validated by code" and "Accept creates the next action".
#[tokio::test]
async fn proposal_validated_and_accepted() {
    let (h, _) = start_at(ON, tuesday()).await;
    let g: GoalDetail = ok(post(
        &h,
        "/v1/goals",
        json!({"title": "Пробежать полумарафон к маю", "framework": "woop"}),
    )
    .await)
    .await;
    let id = g.goal.id.clone();
    let req = h.post(&format!("/v1/goals/{id}/analyze")).json(&json!({}));
    let pending = tokio::spawn(async move { req.send().await.unwrap() });
    let c = h.calls.next().await;
    assert!(c.req.system.as_deref().unwrap().contains("WOOP®"));
    assert!(c.req.response_schema.is_some());
    let (_, user) = c.messages().into_iter().next().unwrap();
    assert!(user.contains("Пробежать полумарафон к маю"), "{user}");
    c.answer(&[&proposal_json()]);
    let a: Analysis = ok(pending.await.unwrap()).await;
    let p = &a.proposal;
    assert_eq!(a.status, "pending");
    let na = p.next_action.as_ref().unwrap();
    assert_eq!(
        na.due.as_ref().unwrap().value.as_deref(),
        Some("2026-12-05")
    );
    assert_eq!(
        p.target.as_ref().unwrap().value.as_deref(),
        Some("2027-05-01")
    );
    assert_eq!(p.obstacles, vec!["Усталость после работы".to_string()]);
    assert!(
        a.warnings.iter().any(|w| w.contains("percentage")),
        "{:?}",
        a.warnings
    );
    assert_eq!(p.key_results[0].start, Some(0.0));
    // accept with an edited target of the second key result
    let d: GoalDetail = ok(post(
        &h,
        &format!("/v1/goals/{id}/analyses/latest/accept"),
        json!({
            "use_refined_title": true,
            "key_results": [
                {"title": "Длинная пробежка", "unit": "км", "start": 5, "target": 21.1},
                {"title": "Тренировки в неделю", "unit": "раз", "target": 4}
            ]
        }),
    )
    .await)
    .await;
    assert_eq!(d.goal.title, "Пробежать полумарафон (21,1 км) к маю");
    assert_eq!(d.key_results.len(), 2);
    assert_eq!(d.key_results[1].kr.target, Some(4.0));
    assert_eq!(d.goal.if_then.len(), 1);
    let next = d.next_action.unwrap();
    assert_eq!(next.title, "Записаться на забег");
    assert_eq!(next.contexts, vec!["@компьютер".to_string()]);
    assert_eq!(next.due.unwrap().value.as_deref(), Some("2026-12-05"));
    assert_eq!(d.projects.len(), 1);
    assert!(!d.progress.needs_next_action);
    assert_eq!(d.analyses[0].status, "accepted");
    // the action is in the task lists
    let l: lh_proto::TaskList = get(&h, "/v1/tasks?status=next").await;
    assert!(l.items.iter().any(|t| t.title == "Записаться на забег"));
    // accepting twice is a conflict
    let (s, _) = error_code(
        post(
            &h,
            &format!("/v1/goals/{id}/analyses/{}/accept", a.id),
            json!({}),
        )
        .await,
    )
    .await;
    assert_eq!(s, 409);
}

/// goals "Weekly reflection on the framework's day" and "Reflection with a summary".
#[tokio::test]
async fn reflection_with_a_summary() {
    let (h, clock) = start_at(ON, tuesday()).await;
    let g: GoalDetail = ok(post(
        &h,
        "/v1/goals",
        json!({"title": "Бегать", "framework": "woop",
               "key_results": [{"title": "Пробежки", "target": 12}]}),
    )
    .await)
    .await;
    let id = g.goal.id.clone();
    assert_eq!(g.progress.next_reflection.as_deref(), Some("2026-12-04"));
    assert!(!g.progress.reflection_due);
    assert_eq!(g.reflection_questions.len(), 3);
    clock.store(at("2026-12-04T15:00:00Z"), Ordering::SeqCst);
    let d: GoalDetail = get(&h, &format!("/v1/goals/{id}")).await;
    assert!(d.progress.reflection_due);
    let body = json!({"answers": [
        {"question": d.reflection_questions[0], "answer": "Две пробежки"},
        {"question": d.reflection_questions[1], "answer": "Дважды"},
    ]});
    let req = h.post(&format!("/v1/goals/{id}/reflections")).json(&body);
    let pending = tokio::spawn(async move { req.send().await.unwrap() });
    h.calls
        .next()
        .await
        .answer(&["Сделаны две пробежки, план «если–то» сработал дважды. Продолжать."]);
    let o: ReflectionOutcome = ok(pending.await.unwrap()).await;
    assert_eq!(o.reflection.kind, "scheduled");
    assert!(
        o.reflection
            .summary
            .as_deref()
            .unwrap()
            .contains("две пробежки")
    );
    assert_eq!(
        o.detail.progress.next_reflection.as_deref(),
        Some("2026-12-11")
    );
    assert!(!o.detail.progress.reflection_due);
    assert_eq!(o.detail.reflections.len(), 1);
}

/// goals "Summary with an invented number".
#[tokio::test]
async fn summary_with_an_invented_number() {
    let (h, _) = start_at(ON, tuesday()).await;
    let g = half_marathon(&h).await;
    let id = g.goal.id.clone();
    let body = json!({"answers": [{"question": "Что сделано?", "answer": "Пробежал немного"}]});
    let req = h.post(&format!("/v1/goals/{id}/reflections")).json(&body);
    let pending = tokio::spawn(async move { req.send().await.unwrap() });
    h.calls.next().await.answer(&["Пробежано 15 км."]);
    let o: ReflectionOutcome = ok(pending.await.unwrap()).await;
    assert_eq!(o.reflection.kind, "on_demand");
    assert!(o.reflection.summary.is_none());
    assert!(
        o.reflection.warnings[0].contains("summary dropped"),
        "{:?}",
        o.reflection.warnings
    );
    assert_eq!(o.reflection.answers[0].answer, "Пробежал немного");
}

/// goals "Part off refuses writes".
#[tokio::test]
async fn part_off_refuses_writes() {
    let (h, _) = start_at(PART_OFF, tuesday()).await;
    let (s, code) = error_code(post(&h, "/v1/goals", json!({"title": "x"})).await).await;
    assert_eq!((s, code.as_str()), (409, "module_disabled"));
    let (s, _) = error_code(post(&h, "/v1/goals/nope/checkins", json!({"value": 1})).await).await;
    assert_eq!(s, 409);
    let l: GoalList = get(&h, "/v1/goals").await;
    assert!(l.goals.is_empty());
}

/// goals "Events for writes".
#[tokio::test]
async fn events_for_writes() {
    let (h, _) = start_at(ON, tuesday()).await;
    let r = h.get("/v1/goals/events").send().await.unwrap();
    assert!(r.status().is_success());
    let mut s = r.bytes_stream();
    let g = half_marathon(&h).await;
    checkin(&h, &g.goal.id, json!({"value": 3})).await;
    let mut text = String::new();
    while !(text.contains("\"created\"") && text.contains("\"updated\"")) {
        let chunk = tokio::time::timeout(common::WAIT, s.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        text.push_str(&String::from_utf8_lossy(&chunk));
    }
    assert!(text.contains("event: goals_changed"), "{text}");
    assert!(text.contains(&g.goal.id), "{text}");
}

fn names(c: &common::Call) -> Vec<String> {
    c.req.tools.iter().map(|t| t.name.clone()).collect()
}

const TOOLS: [&str; 4] = ["goals_list", "goal_checkin", "goal_analyze", "goal_reflect"];

/// goals "Tools hidden while the part is off".
#[tokio::test]
async fn tools_hidden_while_the_part_is_off() {
    let (h, _) = start_at(PART_OFF, tuesday()).await;
    let t = h.create().await;
    h.say(&t.id, "как мои цели?", Some(M)).await;
    let c = h.calls.next().await;
    let n = names(&c);
    for tool in TOOLS {
        assert!(!n.contains(&tool.to_string()), "{tool} offered: {n:?}");
    }
    assert!(n.contains(&"tasks_now".to_string()), "{n:?}");
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}

/// goals "Check-in through the agent".
#[tokio::test]
async fn checkin_through_the_agent() {
    let (h, _) = start_at(ON, tuesday()).await;
    let g = half_marathon(&h).await;
    let t = h.create().await;
    h.say(&t.id, "сегодня пробежал 12 км", Some(M)).await;
    let c = h.calls.next().await;
    let n = names(&c);
    for tool in TOOLS {
        assert!(n.contains(&tool.to_string()), "{tool} missing: {n:?}");
    }
    c.call_tools(&[(
        "c1",
        "goal_checkin",
        json!({"goal": "полумарафон", "value": 12}),
    )]);
    let c = h.calls.next().await;
    let (out, err) = c.result("c1");
    assert!(!err, "{out}");
    c.answer(&["Записал."]);
    let evs = h.wait_until(&t.id, is_end).await;
    let d: GoalDetail = get(&h, &format!("/v1/goals/{}", g.goal.id)).await;
    assert_eq!(d.progress.percent, Some(57));
    // no card; undo removes the check-in and restores the key result (undoable-actions)
    let undo_id = evs
        .iter()
        .find_map(|e| match &e.kind {
            EventKind::ActionDone {
                summary, undo_id, ..
            } => {
                assert_eq!(summary, "Отметил прогресс: Пробежать полумарафон к маю");
                undo_id.clone()
            }
            EventKind::ApprovalRequested { .. } => panic!("no card expected"),
            _ => None,
        })
        .unwrap();
    let r = h.post(&format!("/v1/undo/{undo_id}")).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let d: GoalDetail = get(&h, &format!("/v1/goals/{}", g.goal.id)).await;
    assert_eq!(d.progress.percent, Some(0));
    assert!(d.checkins.is_empty());
}

/// goals "Brief names a goal behind schedule".
#[tokio::test]
async fn brief_names_a_goal_behind_schedule() {
    let (h, clock) = start_at(NO_MODEL, tuesday()).await;
    let g = half_marathon(&h).await;
    checkin(&h, &g.goal.id, json!({"value": 1})).await;
    clock.store(at("2027-02-01T06:00:00Z"), Ordering::SeqCst);
    let b: lh_proto::brief::Brief = ok(post(&h, "/v1/briefs", json!({})).await).await;
    assert_eq!(b.data.goals.len(), 1);
    assert!(b.data.goals[0].behind && b.data.goals[0].stalled);
    let line = b.text.lines().find(|l| l.starts_with("Цели:")).unwrap();
    assert!(
        line.contains("«Пробежать полумарафон к маю» — отстаёт: 5% при плане 41%"),
        "{line}"
    );
    // part off: no line
    std::fs::write(
        h.config().join("settings.yaml"),
        PART_OFF.replace("default_model: fake/m\n", ""),
    )
    .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    let b: lh_proto::brief::Brief = ok(post(&h, "/v1/briefs", json!({})).await).await;
    assert!(b.data.goals.is_empty());
    assert!(!b.text.contains("Цели:"), "{}", b.text);
}
