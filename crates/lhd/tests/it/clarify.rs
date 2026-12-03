//! tasks-clarify scenarios over HTTP with the scripted fake model: suggestions, due dates
//! computed by code against the capture time, accept/edit/reject, batches, module and model
//! gates, storage, agent tools.

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use futures::StreamExt;
use lh_proto::{
    AcceptBatch, CardList, ClarifyBatch, ClarifyCard, ClarifyOutcome, EventKind, InboxChanged,
    InboxItem, ProjectList, TaskList,
};
use serde_json::{Value, json};
use tokio::task::JoinHandle;

use common::{Harness, is_end};

const M: &str = "fake/m";

fn at(iso_utc: &str) -> i64 {
    iso_utc.parse::<jiff::Timestamp>().unwrap().as_microsecond()
}

/// 2026-12-01T09:48 Europe/Moscow (Tuesday).
fn tuesday() -> i64 {
    at("2026-12-01T06:48:00Z")
}

/// 2026-11-30T09:00 Europe/Moscow (Monday).
fn monday() -> i64 {
    at("2026-11-30T06:00:00Z")
}

const ON: &str = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\ndefault_model: fake/m\nmodules:\n  productivity:\n    enabled: true\n";
const OFF: &str = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\ndefault_model: fake/m\n";
const NO_MODEL: &str = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\nmodules:\n  productivity:\n    enabled: true\n";

fn home(yaml: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::fs::write(home.path().join("config/settings.yaml"), yaml).unwrap();
    home
}

async fn start_home(home: tempfile::TempDir, now_us: i64) -> (Harness, Arc<AtomicI64>) {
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

async fn start_at(yaml: &str, now_us: i64) -> (Harness, Arc<AtomicI64>) {
    start_home(home(yaml), now_us).await
}

async fn start() -> Harness {
    start_at(ON, tuesday()).await.0
}

async fn captured(h: &Harness, text: &str) -> InboxItem {
    let r = h
        .post("/v1/inbox")
        .json(&json!({"text": text}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 201);
    r.json().await.unwrap()
}

/// POST in the background (the request waits for the model the test drives).
fn post_bg(h: &Harness, path: &str, body: Value) -> JoinHandle<reqwest::Response> {
    let req = h.post(path).json(&body);
    tokio::spawn(async move { req.send().await.unwrap() })
}

async fn ok<T: serde::de::DeserializeOwned>(r: reqwest::Response) -> T {
    let s = r.status();
    let t = r.text().await.unwrap();
    assert!(s.is_success(), "{s}: {t}");
    serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {t}"))
}

async fn error_code(r: reqwest::Response) -> (u16, String, String) {
    let s = r.status().as_u16();
    let e: lh_proto::ApiError = r.json().await.unwrap();
    (s, e.error.code, e.error.message)
}

#[allow(clippy::too_many_arguments)]
fn answer(
    kind: &str,
    next: Option<&str>,
    project: Option<&str>,
    context: Option<&str>,
    due: Option<&str>,
    waiting: Option<&str>,
    energy: Option<&str>,
    est: Option<u32>,
) -> String {
    json!({
        "kind": kind, "next_action": next, "project": project, "context": context,
        "due_phrase": due, "waiting_on": waiting, "energy": energy, "estimate_min": est,
        "reason": "так проще",
    })
    .to_string()
}

fn simple(kind: &str, next: &str) -> String {
    answer(kind, Some(next), None, None, None, None, None, None)
}

/// Clarify one item; the fake model answers `answer_json`.
async fn clarify(h: &Harness, id: &str, answer_json: &str) -> ClarifyCard {
    let r = post_bg(h, &format!("/v1/inbox/{id}/clarify"), json!({}));
    let c = h.calls.next().await;
    assert!(c.req.response_schema.is_some());
    c.answer(&[answer_json]);
    ok(r.await.unwrap()).await
}

async fn accept(h: &Harness, id: &str, body: Value) -> reqwest::Response {
    h.post(&format!("/v1/inbox/{id}/accept"))
        .json(&body)
        .send()
        .await
        .unwrap()
}

async fn tasks(h: &Harness, status: &str) -> Vec<lh_proto::TaskItem> {
    ok::<TaskList>(
        h.get(&format!("/v1/tasks?status={status}"))
            .send()
            .await
            .unwrap(),
    )
    .await
    .items
}

async fn projects(h: &Harness) -> Vec<lh_proto::Project> {
    ok::<ProjectList>(h.get("/v1/projects").send().await.unwrap())
        .await
        .projects
}

async fn inbox(h: &Harness, id: &str) -> InboxItem {
    ok(h.get(&format!("/v1/inbox/{id}")).send().await.unwrap()).await
}

async fn cards(h: &Harness) -> Vec<ClarifyCard> {
    ok::<CardList>(h.get("/v1/inbox/suggestions").send().await.unwrap())
        .await
        .cards
}

fn oleg() -> String {
    answer(
        "action",
        Some("Позвонить Олегу насчёт договора"),
        None,
        Some("@телефон"),
        Some("до пятницы"),
        None,
        Some("low"),
        Some(10),
    )
}

/// tasks-clarify "Action with context and due date".
#[tokio::test]
async fn action_with_context_and_due_date() {
    let h = start().await;
    let it = captured(&h, "позвонить Олегу насчёт договора до пятницы").await;
    let r = post_bg(&h, &format!("/v1/inbox/{}/clarify", it.id), json!({}));
    let c = h.calls.next().await;
    let schema = c.req.response_schema.clone().unwrap();
    assert_eq!(schema["additionalProperties"], json!(false));
    let props = schema["properties"].as_object().unwrap();
    assert!(
        props.keys().all(|k| !k.contains("date") && k != "due"),
        "{props:?}"
    );
    let text: String = c.messages().into_iter().map(|(_, t)| t).collect();
    assert!(text.contains("2026-12-01T09:48+03:00"), "now line: {text}");
    assert!(text.contains("<<<ITEM\nпозвонить Олегу насчёт договора до пятницы\nITEM>>>"));
    c.answer(&[&oleg()]);
    let card: ClarifyCard = ok(r.await.unwrap()).await;
    let s = &card.suggestion;
    assert_eq!(s.fields.kind, "action");
    assert_eq!(
        s.fields.next_action.as_deref(),
        Some("Позвонить Олегу насчёт договора")
    );
    assert_eq!(s.fields.context.as_deref(), Some("@телефон"));
    assert_eq!(s.fields.energy.as_deref(), Some("low"));
    assert_eq!(s.fields.estimate_min, Some(10));
    let due = s.fields.due.as_ref().expect("due");
    assert_eq!(due.value.as_deref(), Some("2026-12-04"));
    assert!(!s.two_minute);
    assert_eq!(cards(&h).await.len(), 1);
}

/// tasks-clarify "Invalid model answer".
#[tokio::test]
async fn invalid_model_answer() {
    let h = start().await;
    let it = captured(&h, "что-то").await;
    let r = post_bg(&h, &format!("/v1/inbox/{}/clarify", it.id), json!({}));
    h.calls.next().await.answer(&["конечно! вот ответ"]);
    let (s, code, _) = error_code(r.await.unwrap()).await;
    assert_eq!((s, code.as_str()), (502, "model_error"));
    assert!(cards(&h).await.is_empty());
    assert_eq!(inbox(&h, &it.id).await.status, "inbox");
}

/// tasks-clarify "Due anchored at the capture time".
#[tokio::test]
async fn due_anchored_at_the_capture_time() {
    let (h, clock) = start_at(ON, tuesday()).await;
    let it = captured(&h, "сделать отчёт завтра").await;
    clock.store(at("2026-12-03T07:00:00Z"), Ordering::SeqCst);
    let card = clarify(
        &h,
        &it.id,
        &answer(
            "action",
            Some("Сделать отчёт"),
            None,
            None,
            Some("завтра"),
            None,
            None,
            None,
        ),
    )
    .await;
    let due = card.suggestion.fields.due.expect("due");
    assert_eq!(due.value.as_deref(), Some("2026-12-02"));
}

/// tasks-clarify "Invented phrase dropped".
#[tokio::test]
async fn invented_phrase_dropped() {
    let h = start().await;
    let it = captured(&h, "купить хлеб").await;
    let card = clarify(
        &h,
        &it.id,
        &answer(
            "action",
            Some("Купить хлеб"),
            None,
            Some("@город"),
            Some("в понедельник"),
            None,
            None,
            Some(15),
        ),
    )
    .await;
    assert_eq!(card.suggestion.fields.due, None);
    assert!(
        card.suggestion
            .warnings
            .iter()
            .any(|w| w.contains("в понедельник")),
        "{:?}",
        card.suggestion.warnings
    );
}

/// tasks-clarify "Uncovered phrase goes through the temporal fallback".
#[tokio::test]
async fn uncovered_phrase_goes_through_the_temporal_fallback() {
    let h = start().await;
    let it = captured(&h, "созвониться с Аней часа через два").await;
    let r = post_bg(&h, &format!("/v1/inbox/{}/clarify", it.id), json!({}));
    h.calls.next().await.answer(&[&answer(
        "action",
        Some("Созвониться с Аней"),
        None,
        Some("@телефон"),
        Some("часа через два"),
        None,
        None,
        Some(15),
    )]);
    // the uncovered phrase goes to the model with the temporal expression schema
    let x = h.calls.next().await;
    let schema = x.req.response_schema.clone().expect("schema");
    assert!(schema["properties"].get("offset").is_some(), "{schema}");
    x.answer(&[r#"{"kind": "relative", "offset": {"years": null, "months": null, "weeks": null, "days": null, "hours": 2, "minutes": null}, "anchor": null, "time": null}"#]);
    let card: ClarifyCard = ok(r.await.unwrap()).await;
    let due = card.suggestion.fields.due.expect("due");
    assert!(
        due.value
            .as_deref()
            .unwrap_or("")
            .starts_with("2026-12-01T11:48"),
        "{due:?}"
    );
}

fn thursday_answer() -> String {
    answer(
        "action",
        Some("Позвонить маме"),
        None,
        Some("@телефон"),
        Some("в следующий четверг"),
        None,
        None,
        Some(10),
    )
}

/// tasks-clarify "Choose and remember".
#[tokio::test]
async fn choose_and_remember() {
    let (h, clock) = start_at(ON, monday()).await;
    let it = captured(&h, "позвонить маме в следующий четверг").await;
    let card = clarify(&h, &it.id, &thursday_answer()).await;
    let due = card.suggestion.fields.due.clone().expect("due");
    assert_eq!(due.value, None);
    assert_eq!(due.candidates, ["2026-12-03", "2026-12-10"]);
    assert_eq!(card.suggestion.rule_options.len(), 2);
    let (s, code, msg) = error_code(accept(&h, &it.id, json!({})).await).await;
    assert_eq!((s, code.as_str()), (400, "invalid_request"), "{msg}");
    assert!(
        msg.contains("2026-12-03") && msg.contains("2026-12-10"),
        "{msg}"
    );
    let o: ClarifyOutcome = ok(accept(
        &h,
        &it.id,
        json!({"edit": {"due": "2026-12-10"}, "remember_rule": true}),
    )
    .await)
    .await;
    let item = o.item.expect("item");
    assert_eq!(item.due.unwrap().value.as_deref(), Some("2026-12-10"));
    assert!(o.rule_fact_id.is_some());
    // a week later, again on a Monday: no question
    clock.store(at("2026-12-07T06:00:00Z"), Ordering::SeqCst);
    let it2 = captured(&h, "позвонить маме в следующий четверг").await;
    let card = clarify(&h, &it2.id, &thursday_answer()).await;
    let due = card.suggestion.fields.due.expect("due");
    assert_eq!(due.value.as_deref(), Some("2026-12-17"), "{due:?}");
}

/// tasks-clarify "Remember on an ambiguity without a rule": a bare hour has candidates but no
/// rule; `remember_rule` accepts with the chosen date and warns that no rule was saved.
#[tokio::test]
async fn remember_on_an_ambiguity_without_a_rule() {
    let (h, _clock) = start_at(ON, monday()).await;
    let it = captured(&h, "позвонить Олегу в 7").await;
    let card = clarify(
        &h,
        &it.id,
        &answer(
            "action",
            Some("Позвонить Олегу"),
            None,
            Some("@телефон"),
            Some("в 7"),
            None,
            None,
            Some(10),
        ),
    )
    .await;
    let due = card.suggestion.fields.due.clone().expect("due");
    assert_eq!(due.value, None, "{due:?}");
    assert_eq!(due.candidates.len(), 2, "{due:?}");
    assert!(card.suggestion.rule_options.is_empty(), "{card:?}");
    let chosen = due.candidates[1].clone();
    let o: ClarifyOutcome = ok(accept(
        &h,
        &it.id,
        json!({"edit": {"due": chosen}, "remember_rule": true}),
    )
    .await)
    .await;
    let item = o.item.expect("item");
    assert_eq!(item.due.unwrap().value.as_deref(), Some(chosen.as_str()));
    assert_eq!(o.inbox.status, "processed");
    assert_eq!(o.rule_fact_id, None);
    assert_eq!(o.warnings, [lhd::clarify::NO_RULE_WARNING]);
}

/// tasks-clarify "Done at once".
#[tokio::test]
async fn done_at_once() {
    let h = start().await;
    let it = captured(&h, "ответить Ане да").await;
    let card = clarify(
        &h,
        &it.id,
        &answer(
            "action",
            Some("Ответить Ане «да»"),
            None,
            Some("@телефон"),
            None,
            None,
            Some("low"),
            Some(2),
        ),
    )
    .await;
    assert!(card.suggestion.two_minute);
    let o: ClarifyOutcome = ok(accept(&h, &it.id, json!({"done": true})).await).await;
    let item = o.item.unwrap();
    assert_eq!(item.status, "done");
    assert!(item.completed_at.is_some());
    assert_eq!(o.inbox.status, "processed");
    assert_eq!(tasks(&h, "done").await.len(), 1);
}

async fn next_inbox_event(
    s: &mut futures::stream::BoxStream<'static, reqwest::Result<axum::body::Bytes>>,
    buf: &mut String,
) -> InboxChanged {
    tokio::time::timeout(common::WAIT, async {
        loop {
            if let Some(end) = buf.find("\n\n") {
                let block: String = buf.drain(..end + 2).collect();
                if block.contains("event: inbox_changed") {
                    let data = block
                        .lines()
                        .find_map(|l| l.strip_prefix("data: "))
                        .expect("data line");
                    return serde_json::from_str(data).unwrap();
                }
                continue;
            }
            let chunk = s.next().await.expect("stream ended").unwrap();
            buf.push_str(&String::from_utf8_lossy(&chunk));
        }
    })
    .await
    .expect("no inbox_changed event")
}

/// tasks-clarify "Accept an action".
#[tokio::test]
async fn accept_an_action() {
    let h = start().await;
    let it = captured(&h, "позвонить Олегу насчёт договора до пятницы").await;
    clarify(&h, &it.id, &oleg()).await;
    let r = h.get("/v1/inbox/events").send().await.unwrap();
    let mut s = r.bytes_stream().boxed();
    let mut buf = String::new();
    let o: ClarifyOutcome = ok(accept(&h, &it.id, json!({})).await).await;
    assert!(!o.example_saved);
    let l = tasks(&h, "next").await;
    assert_eq!(l.len(), 1);
    let t = &l[0];
    assert_eq!(t.title, "Позвонить Олегу насчёт договора");
    assert_eq!(t.contexts, ["@телефон"]);
    assert_eq!(t.due.as_ref().unwrap().value.as_deref(), Some("2026-12-04"));
    assert_eq!(t.energy.as_deref(), Some("low"));
    assert_eq!(t.estimate_min, Some(10));
    assert_eq!(t.inbox_id.as_deref(), Some(it.id.as_str()));
    assert_eq!(inbox(&h, &it.id).await.status, "processed");
    let ev = next_inbox_event(&mut s, &mut buf).await;
    assert_eq!(
        (ev.change.as_str(), ev.id.as_str()),
        ("updated", it.id.as_str())
    );
    assert_eq!(ev.item.unwrap().status, "processed");
    assert!(cards(&h).await.is_empty());
    // a second accept: the item left the Inbox
    let (s, code, _) = error_code(accept(&h, &it.id, json!({})).await).await;
    assert_eq!((s, code.as_str()), (409, "conflict"));
}

/// tasks-clarify "Project reused by outcome".
#[tokio::test]
async fn project_reused_by_outcome() {
    let h = start().await;
    let a = captured(&h, "ремонт на кухне").await;
    let b = captured(&h, "выбрать плитку для кухни").await;
    clarify(
        &h,
        &a.id,
        &answer(
            "project",
            Some("Вызвать замерщика"),
            Some("Ремонт на кухне"),
            Some("@телефон"),
            None,
            None,
            None,
            Some(15),
        ),
    )
    .await;
    ok::<ClarifyOutcome>(accept(&h, &a.id, json!({})).await).await;
    // the second prompt lists the project
    let r = post_bg(&h, &format!("/v1/inbox/{}/clarify", b.id), json!({}));
    let c = h.calls.next().await;
    let text: String = c.messages().into_iter().map(|(_, t)| t).collect();
    assert!(text.contains("- Ремонт на кухне"), "{text}");
    c.answer(&[&answer(
        "action",
        Some("Выбрать плитку"),
        Some("ремонт на кухне"),
        Some("@город"),
        None,
        None,
        None,
        Some(60),
    )]);
    let card: ClarifyCard = ok(r.await.unwrap()).await;
    assert!(card.suggestion.project_id.is_some());
    ok::<ClarifyOutcome>(accept(&h, &b.id, json!({})).await).await;
    let p = projects(&h).await;
    assert_eq!(p.len(), 1);
    assert_eq!(p[0].outcome, "Ремонт на кухне");
    let l = tasks(&h, "next").await;
    assert_eq!(l.len(), 2);
    assert!(
        l.iter()
            .all(|t| t.project_id.as_deref() == Some(p[0].id.as_str()))
    );
}

/// tasks-clarify "Waiting, someday, reference and trash".
#[tokio::test]
async fn waiting_someday_reference_and_trash() {
    let h = start().await;
    let w = captured(&h, "Олег пришлёт договор в пятницу").await;
    let s = captured(&h, "выучить испанский").await;
    let r = captured(&h, "код домофона 1234").await;
    let t = captured(&h, "ааааа").await;
    clarify(
        &h,
        &w.id,
        &answer(
            "waiting",
            Some("Договор от Олега"),
            None,
            None,
            Some("в пятницу"),
            Some("Олег"),
            None,
            None,
        ),
    )
    .await;
    clarify(&h, &s.id, &simple("someday", "Выучить испанский")).await;
    clarify(&h, &r.id, &simple("reference", "Код домофона")).await;
    clarify(&h, &t.id, &simple("trash", "")).await;
    let b: AcceptBatch = ok(h
        .post("/v1/inbox/accept")
        .json(&json!({"ids": [w.id, s.id, r.id, t.id]}))
        .send()
        .await
        .unwrap())
    .await;
    assert!(b.errors.is_empty(), "{:?}", b.errors);
    let waiting = tasks(&h, "waiting").await;
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].waiting_on.as_deref(), Some("Олег"));
    assert_eq!(
        waiting[0].due.as_ref().unwrap().value.as_deref(),
        Some("2026-12-04")
    );
    assert_eq!(tasks(&h, "someday").await.len(), 1);
    assert_eq!(tasks(&h, "reference").await[0].title, "Код домофона");
    assert_eq!(tasks(&h, "all").await.len(), 3);
    assert_eq!(inbox(&h, &t.id).await.status, "trashed");
    assert_eq!(inbox(&h, &r.id).await.status, "processed");
}

/// tasks-clarify "Stale suggestion refused".
#[tokio::test]
async fn stale_suggestion_refused() {
    let h = start().await;
    let it = captured(&h, "купить молоко").await;
    clarify(&h, &it.id, &simple("action", "Купить молоко")).await;
    let r = h
        .http
        .patch(h.url(&format!("/v1/inbox/{}", it.id)))
        .bearer_auth(&h.token)
        .json(&json!({"text": "купить кефир"}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let (s, code, _) = error_code(accept(&h, &it.id, json!({})).await).await;
    assert_eq!((s, code.as_str()), (409, "conflict"));
    assert!(cards(&h).await.is_empty());
    assert!(tasks(&h, "all").await.is_empty());
}

/// tasks-clarify "Edited before accept".
#[tokio::test]
async fn edited_before_accept() {
    let h = start().await;
    let it = captured(&h, "позвонить Олегу насчёт договора до пятницы").await;
    clarify(&h, &it.id, &oleg()).await;
    let o: ClarifyOutcome = ok(accept(
        &h,
        &it.id,
        json!({"edit": {"context": "@компьютер", "due": "в понедельник"}}),
    )
    .await)
    .await;
    assert!(o.example_saved);
    let t = o.item.unwrap();
    assert_eq!(t.contexts, ["@компьютер"]);
    assert_eq!(t.due.unwrap().value.as_deref(), Some("2026-12-07"));
    // a due phrase the rules cannot read is refused, not sent to a model
    let it2 = captured(&h, "написать отчёт").await;
    clarify(&h, &it2.id, &simple("action", "Написать отчёт")).await;
    let (s, code, _) =
        error_code(accept(&h, &it2.id, json!({"edit": {"due": "когда будет время"}})).await).await;
    assert_eq!((s, code.as_str()), (400, "invalid_request"));
    // the next clarify request carries the correction
    let r = post_bg(&h, &format!("/v1/inbox/{}/clarify", it2.id), json!({}));
    let c = h.calls.next().await;
    let text: String = c.messages().into_iter().map(|(_, t)| t).collect();
    assert!(text.contains("Earlier corrections"), "{text}");
    assert!(text.contains("context \"@компьютер\""), "{text}");
    c.answer(&[&simple("action", "Написать отчёт")]);
    ok::<ClarifyCard>(r.await.unwrap()).await;
}

/// tasks-clarify "Reject keeps the item".
#[tokio::test]
async fn reject_keeps_the_item() {
    let h = start().await;
    let it = captured(&h, "подумать о поездке").await;
    clarify(&h, &it.id, &simple("someday", "Поездка")).await;
    let r = h
        .post(&format!("/v1/inbox/{}/reject", it.id))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(inbox(&h, &it.id).await.status, "inbox");
    assert!(cards(&h).await.is_empty());
    assert!(tasks(&h, "all").await.is_empty());
}

/// tasks-clarify "Clarify the whole Inbox".
#[tokio::test]
async fn clarify_the_whole_inbox() {
    let h = start().await;
    let done = captured(&h, "уже разобрано").await;
    clarify(&h, &done.id, &simple("trash", "")).await;
    ok::<ClarifyOutcome>(accept(&h, &done.id, json!({})).await).await;
    let a = captured(&h, "первое").await;
    let b = captured(&h, "второе").await;
    let c3 = captured(&h, "третье").await;
    let r = post_bg(&h, "/v1/inbox/clarify", json!({}));
    h.calls.next().await.answer(&[&simple("action", "Первое")]);
    h.calls.next().await.answer(&["{не json"]);
    h.calls.next().await.answer(&[&simple("action", "Третье")]);
    let batch: ClarifyBatch = ok(r.await.unwrap()).await;
    let ids: Vec<&str> = batch.cards.iter().map(|c| c.item.id.as_str()).collect();
    assert_eq!(ids, [a.id.as_str(), c3.id.as_str()]);
    assert_eq!(batch.errors.len(), 1);
    assert_eq!(batch.errors[0].id, b.id);
    assert_eq!(batch.errors[0].code, "model_error");
    assert_eq!(cards(&h).await.len(), 2);
    assert!(!h.calls.pending().await);
    // accept a batch
    let o: AcceptBatch = ok(h
        .post("/v1/inbox/accept")
        .json(&json!({"ids": [a.id, c3.id]}))
        .send()
        .await
        .unwrap())
    .await;
    assert_eq!(o.outcomes.len(), 2);
    assert_eq!(inbox(&h, &a.id).await.status, "processed");
    assert_eq!(inbox(&h, &c3.id).await.status, "processed");
    assert_eq!(tasks(&h, "next").await.len(), 2);
    // only the failed item is left to clarify
    let r = post_bg(&h, "/v1/inbox/clarify", json!({}));
    h.calls.next().await.answer(&[&simple("action", "Второе")]);
    let batch: ClarifyBatch = ok(r.await.unwrap()).await;
    assert_eq!(batch.cards.len(), 1);
    assert_eq!(batch.cards[0].item.id, b.id);
}

/// tasks-clarify "Module off".
#[tokio::test]
async fn module_off() {
    let (h, _) = start_at(OFF, tuesday()).await;
    let it = captured(&h, "купить хлеб").await;
    for path in [
        format!("/v1/inbox/{}/clarify", it.id),
        format!("/v1/inbox/{}/accept", it.id),
        format!("/v1/inbox/{}/reject", it.id),
        "/v1/inbox/clarify".to_string(),
    ] {
        let r = h.post(&path).json(&json!({})).send().await.unwrap();
        let (s, code, _) = error_code(r).await;
        assert_eq!((s, code.as_str()), (409, "module_disabled"), "{path}");
    }
    assert!(!h.calls.pending().await);
    // data stays readable
    assert!(tasks(&h, "all").await.is_empty());
    assert!(cards(&h).await.is_empty());
}

/// tasks-clarify "No model".
#[tokio::test]
async fn no_model() {
    let (h, _) = start_at(NO_MODEL, tuesday()).await;
    let it = captured(&h, "купить хлеб").await;
    let r = h
        .post(&format!("/v1/inbox/{}/clarify", it.id))
        .send()
        .await
        .unwrap();
    let (s, code, _) = error_code(r).await;
    assert_eq!((s, code.as_str()), (409, "no_model"));
}

/// tasks-clarify "Items survive a restart".
#[tokio::test]
async fn items_survive_a_restart() {
    let home = home(ON);
    let (model, calls) = common::fake_model();
    let opts = |m: Arc<dyn lhd::ModelClient>| {
        lhd::Options::new(home.path().join("data"), home.path().join("config"), m)
    };
    let d = lhd::Daemon::open(opts(model.clone())).unwrap();
    let it = d
        .inbox()
        .capture(lhd::inbox::Capture {
            text: "ремонт на кухне".into(),
            channel: "cli".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    let c = d.clarify().clone();
    let id = it.id.clone();
    let job = tokio::spawn(async move { c.clarify(&id).await });
    calls.next().await.answer(&[&answer(
        "project",
        Some("Вызвать замерщика"),
        Some("Ремонт на кухне"),
        None,
        None,
        None,
        None,
        None,
    )]);
    job.await.unwrap().unwrap();
    d.clarify()
        .accept(&it.id, Default::default())
        .await
        .unwrap();
    d.shutdown().await;
    drop(d);
    let d = lhd::Daemon::open(opts(model)).unwrap();
    let p = d.clarify().projects("active").await.unwrap();
    assert_eq!(p.len(), 1);
    assert_eq!(p[0].outcome, "Ремонт на кухне");
    let l = d.clarify().tasks("next").await.unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].project_id.as_deref(), Some(p[0].id.as_str()));
    assert_eq!(d.inbox().get(&it.id).await.unwrap().status, "processed");
}

fn names(c: &common::Call) -> Vec<String> {
    c.req.tools.iter().map(|t| t.name.clone()).collect()
}

/// tasks-clarify "Tools hidden while off".
#[tokio::test]
async fn tools_hidden_while_off() {
    let (h, _) = start_at(OFF, tuesday()).await;
    let t = h.create().await;
    h.say(&t.id, "разбери входящие", Some(M)).await;
    let c = h.calls.next().await;
    let n = names(&c);
    for tool in ["inbox_list", "inbox_clarify", "inbox_process"] {
        assert!(!n.contains(&tool.to_string()), "{tool} offered: {n:?}");
    }
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}

/// tasks-clarify "Process an item through the agent".
#[tokio::test]
async fn process_an_item_through_the_agent() {
    let h = start().await;
    let it = captured(&h, "разобрать гардероб").await;
    let t = h.create().await;
    h.say(&t.id, "разбери входящие", Some(M)).await;
    let c = h.calls.next().await;
    let n = names(&c);
    for tool in ["inbox_list", "inbox_clarify", "inbox_process"] {
        assert!(n.contains(&tool.to_string()), "{tool} missing: {n:?}");
    }
    c.call_tools(&[("l1", "inbox_list", json!({}))]);
    let c = h.calls.next().await;
    let (out, err) = c.result("l1");
    assert!(!err && out.contains(&it.id), "{out}");
    c.call_tools(&[("c1", "inbox_clarify", json!({"id": it.id}))]);
    // the clarify call itself
    h.calls.next().await.answer(&[&answer(
        "action",
        Some("Разобрать гардероб"),
        None,
        Some("@город"),
        None,
        None,
        Some("medium"),
        Some(60),
    )]);
    let c = h.calls.next().await;
    let (out, err) = c.result("c1");
    assert!(!err && out.contains("@город"), "{out}");
    c.call_tools(&[(
        "p1",
        "inbox_process",
        json!({"id": it.id, "context": "@дом"}),
    )]);
    let evs = h
        .wait_event(
            &t.id,
            |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == "p1"),
        )
        .await;
    let details = evs
        .iter()
        .find_map(|e| match &e.kind {
            EventKind::ApprovalRequested { details, .. } => details.clone(),
            _ => None,
        })
        .unwrap_or_default();
    assert!(
        details.contains("следующее действие: Разобрать гардероб"),
        "{details}"
    );
    assert!(details.contains("контекст: @дом"), "{details}");
    assert!(tasks(&h, "all").await.is_empty());
    assert_eq!(h.approve(&t.id, "p1", "allow").await, 200);
    let c = h.calls.next().await;
    let (out, err) = c.result("p1");
    assert!(!err, "{out}");
    c.answer(&["Готово"]);
    h.wait_until(&t.id, is_end).await;
    let l = tasks(&h, "next").await;
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].contexts, ["@дом"]);
}

// ---- add-clarify-split -------------------------------------------------------------------

const SCENARIO_9: &str =
    "купить подарок маме до пятницы, позвонить Олегу насчёт договора после обеда";

/// 2026-12-02T09:00 Europe/Moscow (Wednesday).
fn wednesday() -> i64 {
    at("2026-12-02T06:00:00Z")
}

fn part_json(text: &str, next: &str, context: &str, due: Option<&str>) -> Value {
    json!({
        "text": text, "kind": "action", "next_action": next, "project": null,
        "context": context, "due_phrase": due, "waiting_on": null, "energy": "low",
        "estimate_min": 15, "reason": null,
    })
}

fn gift_part() -> Value {
    part_json(
        "купить подарок маме до пятницы",
        "Купить подарок маме",
        "@город",
        Some("до пятницы"),
    )
}

fn oleg_part(due: &str) -> Value {
    part_json(
        "позвонить Олегу насчёт договора после обеда",
        "Позвонить Олегу насчёт договора",
        "@телефон",
        Some(due),
    )
}

fn split(parts: &[Value]) -> String {
    json!({ "parts": parts }).to_string()
}

/// tasks-clarify "Two-part split".
#[tokio::test]
async fn two_part_split() {
    let (h, _) = start_at(ON, wednesday()).await;
    let it = captured(&h, SCENARIO_9).await;
    let r = post_bg(&h, &format!("/v1/inbox/{}/clarify", it.id), json!({}));
    let c = h.calls.next().await;
    let schema = c.req.response_schema.clone().unwrap();
    assert!(schema["properties"]["parts"]["items"]["properties"]["text"].is_object());
    let system = c.req.system.clone().unwrap_or_default();
    assert!(system.contains("Never drop content"), "{system}");
    c.answer(&[&split(&[gift_part(), oleg_part("после обеда")])]);
    let card: ClarifyCard = ok(r.await.unwrap()).await;
    let s = &card.suggestion;
    assert_eq!(s.parts.len(), 2);
    assert_eq!(s.fields, s.parts[0].fields, "flat fields are part 1");
    assert_eq!(s.parts[1].fields.context.as_deref(), Some("@телефон"));
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    assert!(!s.incomplete);
    // the card list shows both parts too
    let v: Value = h
        .get("/v1/inbox/suggestions")
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        v["cards"][0]["suggestion"]["parts"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

/// tasks-clarify "Single item unchanged".
#[tokio::test]
async fn single_item_unchanged() {
    let h = start().await;
    let it = captured(&h, "позвонить Олегу насчёт договора до пятницы").await;
    // the split shape with one part …
    let r = post_bg(&h, &format!("/v1/inbox/{}/clarify", it.id), json!({}));
    h.calls.next().await.answer(&[&split(&[part_json(
        "позвонить Олегу насчёт договора до пятницы",
        "Позвонить Олегу насчёт договора",
        "@телефон",
        Some("до пятницы"),
    )])]);
    let v: Value = ok(r.await.unwrap()).await;
    let s = &v["suggestion"];
    assert!(s.get("parts").is_none(), "{s}");
    assert!(s.get("incomplete").is_none(), "{s}");
    assert!(s.get("warnings").is_none(), "{s}");
    assert_eq!(s["kind"], "action");
    assert_eq!(s["context"], "@телефон");
    assert_eq!(s["due"]["value"], "2026-12-04");
    // … and the earlier single-object shape look the same
    let card = clarify(&h, &it.id, &oleg()).await;
    assert!(card.suggestion.parts.is_empty());
    assert_eq!(
        card.suggestion.fields.next_action.as_deref(),
        Some("Позвонить Олегу насчёт договора")
    );
    let o: ClarifyOutcome = ok(accept(&h, &it.id, json!({})).await).await;
    assert!(o.items.is_empty() && o.projects.is_empty());
    assert!(o.item.is_some());
}

/// tasks-clarify "Part phrase not in its text dropped".
#[tokio::test]
async fn part_phrase_not_in_its_text_dropped() {
    let (h, _) = start_at(ON, wednesday()).await;
    let it = captured(&h, SCENARIO_9).await;
    let card = clarify(&h, &it.id, &split(&[gift_part(), oleg_part("до пятницы")])).await;
    let s = &card.suggestion;
    assert_eq!(
        s.parts[0].fields.due.as_ref().unwrap().value.as_deref(),
        Some("2026-12-04")
    );
    assert_eq!(s.parts[1].fields.due, None);
    assert_eq!(s.parts[1].fields.due_phrase, None);
    assert!(
        s.warnings
            .iter()
            .any(|w| w.starts_with("part 2:") && w.contains("до пятницы")),
        "{:?}",
        s.warnings
    );
}

/// tasks-clarify "Dropped task flagged".
#[tokio::test]
async fn dropped_task_flagged() {
    let (h, _) = start_at(ON, wednesday()).await;
    let it = captured(&h, SCENARIO_9).await;
    let card = clarify(&h, &it.id, &split(&[gift_part()])).await;
    let s = &card.suggestion;
    assert!(s.incomplete);
    assert!(
        s.warnings
            .iter()
            .any(|w| w.contains("«позвонить Олегу насчёт договора после обеда»")),
        "{:?}",
        s.warnings
    );
    let b: AcceptBatch = ok(h
        .post("/v1/inbox/accept")
        .json(&json!({"ids": [it.id]}))
        .send()
        .await
        .unwrap())
    .await;
    assert!(b.outcomes.is_empty());
    assert_eq!(b.errors[0].code, "conflict");
    assert_eq!(inbox(&h, &it.id).await.status, "inbox");
    assert!(tasks(&h, "all").await.is_empty());
}

/// tasks-clarify "Accept creates two tasks atomically".
#[tokio::test]
async fn accept_creates_two_tasks_atomically() {
    let (h, _) = start_at(ON, wednesday()).await;
    let it = captured(&h, SCENARIO_9).await;
    clarify(&h, &it.id, &split(&[gift_part(), oleg_part("после обеда")])).await;
    // a bad edit of part 2 writes nothing at all
    let r = accept(
        &h,
        &it.id,
        json!({"parts": [{"part": 2, "edit": {"energy": "huge"}}]}),
    )
    .await;
    assert_eq!(error_code(r).await.0, 400);
    assert!(tasks(&h, "all").await.is_empty());
    assert_eq!(inbox(&h, &it.id).await.status, "inbox");
    let r = accept(&h, &it.id, json!({"parts": [{"part": 3}]})).await;
    assert_eq!(error_code(r).await.0, 400);
    let o: ClarifyOutcome = ok(accept(&h, &it.id, json!({})).await).await;
    assert_eq!(o.inbox.status, "processed");
    assert_eq!(o.items.len(), 2);
    let l = tasks(&h, "next").await;
    assert_eq!(l.len(), 2);
    assert!(
        l.iter()
            .all(|t| t.inbox_id.as_deref() == Some(it.id.as_str()))
    );
    // accepted once: a second accept is refused and creates nothing
    let r = accept(&h, &it.id, json!({})).await;
    assert_eq!(error_code(r).await.0, 409);
    assert_eq!(tasks(&h, "all").await.len(), 2);
}

/// tasks-clarify "Reject one part".
#[tokio::test]
async fn reject_one_part() {
    let (h, _) = start_at(ON, wednesday()).await;
    let it = captured(&h, SCENARIO_9).await;
    clarify(&h, &it.id, &split(&[gift_part(), oleg_part("до пятницы")])).await;
    let r = h
        .post(&format!("/v1/inbox/{}/reject", it.id))
        .json(&json!({"part": 1}))
        .send()
        .await
        .unwrap();
    let v: Value = ok(r).await;
    assert_eq!(v["part"], 1);
    let c = cards(&h).await;
    assert_eq!(c.len(), 1);
    let s = &c[0].suggestion;
    assert!(s.parts.is_empty(), "one part left");
    assert_eq!(
        s.fields.next_action.as_deref(),
        Some("Позвонить Олегу насчёт договора")
    );
    // the warning of the rejected part's neighbour is now unprefixed
    assert!(
        s.warnings.iter().any(|w| w.starts_with("due phrase")),
        "{:?}",
        s.warnings
    );
    let r = h
        .post(&format!("/v1/inbox/{}/reject", it.id))
        .json(&json!({"part": 5}))
        .send()
        .await
        .unwrap();
    assert_eq!(error_code(r).await.0, 400);
    let o: ClarifyOutcome = ok(accept(&h, &it.id, json!({})).await).await;
    assert_eq!(o.inbox.status, "processed");
    let l = tasks(&h, "all").await;
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].title, "Позвонить Олегу насчёт договора");
}

/// tasks-clarify "Edit one part".
#[tokio::test]
async fn edit_one_part() {
    let (h, _) = start_at(ON, wednesday()).await;
    let it = captured(&h, SCENARIO_9).await;
    clarify(&h, &it.id, &split(&[gift_part(), oleg_part("после обеда")])).await;
    // part 1 twice (top level and `parts`) is refused
    let r = accept(
        &h,
        &it.id,
        json!({"edit": {"context": "@дом"}, "parts": [{"part": 1, "edit": {"context": "@дом"}}]}),
    )
    .await;
    assert_eq!(error_code(r).await.0, 400);
    let o: ClarifyOutcome = ok(accept(
        &h,
        &it.id,
        json!({"parts": [{"part": 2, "edit": {"context": "@компьютер"}}]}),
    )
    .await)
    .await;
    assert!(o.example_saved);
    let l = tasks(&h, "next").await;
    let ctx = |title: &str| {
        l.iter()
            .find(|t| t.title == title)
            .unwrap()
            .contexts
            .clone()
    };
    assert_eq!(ctx("Купить подарок маме"), ["@город"]);
    assert_eq!(ctx("Позвонить Олегу насчёт договора"), ["@компьютер"]);
}

/// tasks-clarify "Scenario 9 end to end".
#[tokio::test]
async fn scenario_9_end_to_end() {
    let (h, _) = start_at(ON, wednesday()).await;
    let it = captured(&h, SCENARIO_9).await;
    let card = clarify(&h, &it.id, &split(&[gift_part(), oleg_part("после обеда")])).await;
    assert!(!card.suggestion.incomplete);
    let o: ClarifyOutcome = ok(accept(&h, &it.id, json!({})).await).await;
    assert_eq!(o.inbox.status, "processed");
    let l = tasks(&h, "next").await;
    assert_eq!(l.len(), 2);
    let gift = l.iter().find(|t| t.title == "Купить подарок маме").unwrap();
    assert_eq!(gift.contexts, ["@город"]);
    assert_eq!(
        gift.due.as_ref().unwrap().value.as_deref(),
        Some("2026-12-04")
    );
    let oleg = l
        .iter()
        .find(|t| t.title == "Позвонить Олегу насчёт договора")
        .unwrap();
    assert_eq!(oleg.contexts, ["@телефон"]);
    assert_eq!(
        oleg.due.as_ref().unwrap().value.as_deref(),
        Some("2026-12-02T14:00:00+03:00")
    );
}

/// tasks-clarify "Accept all parts at once" through the agent tool, with a part edit.
#[tokio::test]
async fn process_a_split_item_through_the_agent() {
    let (h, _) = start_at(ON, wednesday()).await;
    let it = captured(&h, SCENARIO_9).await;
    clarify(&h, &it.id, &split(&[gift_part(), oleg_part("после обеда")])).await;
    let t = h.create().await;
    h.say(&t.id, "разбери входящие", Some(M)).await;
    let c = h.calls.next().await;
    c.call_tools(&[(
        "p1",
        "inbox_process",
        json!({"id": it.id, "parts": [{"part": 2, "context": "@дом"}]}),
    )]);
    let evs = h
        .wait_event(
            &t.id,
            |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == "p1"),
        )
        .await;
    let details = evs
        .iter()
        .find_map(|e| match &e.kind {
            EventKind::ApprovalRequested { details, .. } => details.clone(),
            _ => None,
        })
        .unwrap_or_default();
    assert!(
        details.contains("Часть 1:") && details.contains("Часть 2:"),
        "{details}"
    );
    assert!(details.contains("контекст: @дом"), "{details}");
    assert_eq!(h.approve(&t.id, "p1", "allow").await, 200);
    let c = h.calls.next().await;
    let (out, err) = c.result("p1");
    assert!(!err, "{out}");
    assert!(out.contains("\"items\""), "{out}");
    c.answer(&["Готово"]);
    h.wait_until(&t.id, is_end).await;
    assert_eq!(tasks(&h, "next").await.len(), 2);
}
