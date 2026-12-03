//! tasks-lists scenarios over HTTP with a fixed clock: item and project operations, list
//! views, stalled projects, the "what now" ranking, module gate, events, agent tools.

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use futures::StreamExt;
use lh_proto::{
    Completed, EventKind, NextList, NowAnswer, ProjectDetail, ProjectRows, SomedayList, TaskItem,
    TasksChanged, WaitingList,
};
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
const OFF: &str = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\ndefault_model: fake/m\n";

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

async fn start() -> Harness {
    start_at(ON, tuesday()).await.0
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

async fn post(h: &Harness, path: &str, body: Value) -> reqwest::Response {
    h.post(path).json(&body).send().await.unwrap()
}

async fn patch(h: &Harness, path: &str, body: Value) -> reqwest::Response {
    h.http
        .patch(h.url(path))
        .bearer_auth(&h.token)
        .json(&body)
        .send()
        .await
        .unwrap()
}

async fn delete(h: &Harness, path: &str) -> reqwest::Response {
    h.http
        .delete(h.url(path))
        .bearer_auth(&h.token)
        .send()
        .await
        .unwrap()
}

async fn get<T: serde::de::DeserializeOwned>(h: &Harness, path: &str) -> T {
    ok(h.get(path).send().await.unwrap()).await
}

async fn add(h: &Harness, body: Value) -> TaskItem {
    let r = post(h, "/v1/tasks", body).await;
    assert_eq!(r.status(), 201);
    r.json().await.unwrap()
}

async fn titled(h: &Harness, title: &str) -> TaskItem {
    add(h, json!({"title": title})).await
}

async fn project(h: &Harness, body: Value) -> ProjectDetail {
    let r = post(h, "/v1/projects", body).await;
    assert_eq!(r.status(), 201);
    r.json().await.unwrap()
}

fn titles(items: &[TaskItem]) -> Vec<&str> {
    items.iter().map(|i| i.title.as_str()).collect()
}

fn due(it: &TaskItem) -> Option<&str> {
    it.due.as_ref().and_then(|d| d.value.as_deref())
}

/// tasks-lists "Add an action with a phrase due date".
#[tokio::test]
async fn add_an_action_with_a_phrase_due_date() {
    let h = start().await;
    let it = add(
        &h,
        json!({"title": "Купить подарок", "contexts": ["город"], "due": "в пятницу"}),
    )
    .await;
    assert_eq!(it.status, "next");
    assert_eq!(it.contexts, ["@город"]);
    assert_eq!(due(&it), Some("2026-12-04"));
    let back: TaskItem = get(&h, &format!("/v1/tasks/{}", it.id)).await;
    assert_eq!(back, it);
}

/// tasks-lists "Edit and delete".
#[tokio::test]
async fn edit_and_delete() {
    let h = start().await;
    let it = add(&h, json!({"title": "Полить цветы", "due": "завтра"})).await;
    assert!(it.due.is_some());
    let p: TaskItem = ok(patch(
        &h,
        &format!("/v1/tasks/{}", it.id),
        json!({"contexts": ["Дом"], "estimate_min": 20, "due": ""}),
    )
    .await)
    .await;
    assert_eq!(p.contexts, ["@дом"]);
    assert_eq!(p.estimate_min, Some(20));
    assert_eq!(p.due, None);
    assert_eq!(p.title, "Полить цветы");
    let r = delete(&h, &format!("/v1/tasks/{}", it.id)).await;
    assert_eq!(r.status(), 200);
    let r = h.get(&format!("/v1/tasks/{}", it.id)).send().await.unwrap();
    assert_eq!(r.status(), 404);
}

/// tasks-lists "Invalid input refused".
#[tokio::test]
async fn invalid_input_refused() {
    let h = start().await;
    let (s, code, _) =
        error_code(post(&h, "/v1/tasks", json!({"title": "x", "list": "later"})).await).await;
    assert_eq!((s, code.as_str()), (400, "invalid_request"));
    let (s, code, _) =
        error_code(post(&h, "/v1/tasks", json!({"title": "x", "list": "waiting"})).await).await;
    assert_eq!((s, code.as_str()), (400, "invalid_request"));
    let (s, code, msg) = error_code(
        post(
            &h,
            "/v1/tasks",
            json!({"title": "x", "due": "в следующий четверг"}),
        )
        .await,
    )
    .await;
    assert_eq!((s, code.as_str()), (400, "invalid_request"));
    assert!(
        msg.contains("2026-12-03") && msg.contains("2026-12-10"),
        "{msg}"
    );
    let all: lh_proto::TaskList = get(&h, "/v1/tasks?status=all").await;
    assert!(all.items.is_empty());
}

/// tasks-lists "Complete the last action of a project".
#[tokio::test]
async fn complete_the_last_action_of_a_project() {
    let h = start().await;
    let p = project(
        &h,
        json!({"outcome": "Ремонт на кухне", "next_action": "Позвонить мастеру"}),
    )
    .await;
    let id = &p.items[0].id;
    let c: Completed = ok(post(&h, &format!("/v1/tasks/{id}/complete"), json!({})).await).await;
    assert_eq!(c.item.status, "done");
    let at = c.item.completed_at.clone().unwrap();
    assert!(at.starts_with("2026-12-01T06:48:00."), "{at}");
    assert_eq!(c.project.unwrap().outcome, "Ремонт на кухне");
    assert!(c.project_stalled);
}

/// tasks-lists "Complete twice".
#[tokio::test]
async fn complete_twice() {
    let (h, clock) = start_at(ON, tuesday()).await;
    let it = titled(&h, "Ответить Ане").await;
    let a: Completed =
        ok(post(&h, &format!("/v1/tasks/{}/complete", it.id), json!({})).await).await;
    clock.store(at("2026-12-02T08:00:00Z"), Ordering::SeqCst);
    let b: Completed =
        ok(post(&h, &format!("/v1/tasks/{}/complete", it.id), json!({})).await).await;
    assert_eq!(a.item.completed_at, b.item.completed_at);
    assert!(!b.project_stalled);
}

fn in_next(l: &NextList, title: &str) -> bool {
    l.groups
        .iter()
        .any(|g| g.items.iter().any(|i| i.title == title))
}

/// tasks-lists "Deferred until tomorrow".
#[tokio::test]
async fn deferred_until_tomorrow() {
    let (h, clock) = start_at(ON, tuesday()).await;
    let it = titled(&h, "Записаться к врачу").await;
    let d: TaskItem = ok(post(
        &h,
        &format!("/v1/tasks/{}/defer", it.id),
        json!({"until": "до завтра"}),
    )
    .await)
    .await;
    assert_eq!(
        d.defer_until.as_ref().and_then(|d| d.value.as_deref()),
        Some("2026-12-02")
    );
    let l: NextList = get(&h, "/v1/lists/next").await;
    assert!(!in_next(&l, "Записаться к врачу"));
    let l: NextList = get(&h, "/v1/lists/next?deferred=true").await;
    assert!(in_next(&l, "Записаться к врачу"));
    let n: NowAnswer = get(&h, "/v1/now").await;
    assert_eq!(n.total, 0);
    clock.store(at("2026-12-02T06:00:00Z"), Ordering::SeqCst);
    let l: NextList = get(&h, "/v1/lists/next").await;
    assert!(in_next(&l, "Записаться к врачу"));
    let n: NowAnswer = get(&h, "/v1/now").await;
    assert_eq!(n.total, 1);
}

/// tasks-lists "Move through the lists".
#[tokio::test]
async fn move_through_the_lists() {
    let h = start().await;
    let it = titled(&h, "Получить договор").await;
    let path = format!("/v1/tasks/{}/move", it.id);
    let m: TaskItem =
        ok(post(&h, &path, json!({"list": "waiting", "waiting_on": "Олег"})).await).await;
    assert_eq!(
        (m.status.as_str(), m.waiting_on.as_deref()),
        ("waiting", Some("Олег"))
    );
    let w: WaitingList = get(&h, "/v1/lists/waiting").await;
    assert_eq!(w.items[0].item.waiting_on.as_deref(), Some("Олег"));
    ok::<TaskItem>(post(&h, &path, json!({"list": "someday"})).await).await;
    let s: SomedayList = get(&h, "/v1/lists/someday").await;
    assert_eq!(titles(&s.items), ["Получить договор"]);
    let c: Completed =
        ok(post(&h, &format!("/v1/tasks/{}/complete", it.id), json!({})).await).await;
    assert!(c.item.completed_at.is_some());
    let back: TaskItem = ok(post(&h, &path, json!({"list": "next"})).await).await;
    assert_eq!(back.status, "next");
    assert_eq!(back.completed_at, None);
}

/// tasks-lists "Waiting needs a person".
#[tokio::test]
async fn waiting_needs_a_person() {
    let h = start().await;
    let it = titled(&h, "Получить ответ").await;
    let r = post(
        &h,
        &format!("/v1/tasks/{}/move", it.id),
        json!({"list": "waiting"}),
    )
    .await;
    let (s, code, _) = error_code(r).await;
    assert_eq!((s, code.as_str()), (400, "invalid_request"));
    let back: TaskItem = get(&h, &format!("/v1/tasks/{}", it.id)).await;
    assert_eq!(back, it);
}

/// tasks-lists "Project with its first action".
#[tokio::test]
async fn project_with_its_first_action() {
    let h = start().await;
    let p = project(
        &h,
        json!({"outcome": "Отпуск в марте", "next_action": "Выбрать даты", "context": "@компьютер"}),
    )
    .await;
    let d: ProjectDetail = get(&h, &format!("/v1/projects/{}", p.project.id)).await;
    assert_eq!(d.project.status, "active");
    assert_eq!(titles(&d.items), ["Выбрать даты"]);
    assert_eq!(d.items[0].status, "next");
    assert_eq!(d.items[0].contexts, ["@компьютер"]);
    assert_eq!(
        d.items[0].project_id.as_deref(),
        Some(p.project.id.as_str())
    );
}

/// tasks-lists "Duplicate outcome".
#[tokio::test]
async fn duplicate_outcome() {
    let h = start().await;
    project(&h, json!({"outcome": "Отпуск в марте"})).await;
    let (s, code, _) =
        error_code(post(&h, "/v1/projects", json!({"outcome": "отпуск в марте"})).await).await;
    assert_eq!((s, code.as_str()), (409, "conflict"));
}

/// tasks-lists "Complete with open items".
#[tokio::test]
async fn complete_with_open_items() {
    let h = start().await;
    let p = project(
        &h,
        json!({"outcome": "Переезд", "next_action": "Найти грузчиков"}),
    )
    .await;
    let path = format!("/v1/projects/{}/complete", p.project.id);
    let (s, code, _) = error_code(post(&h, &path, json!({})).await).await;
    assert_eq!((s, code.as_str()), (409, "conflict"));
    let d: ProjectDetail = ok(post(&h, &path, json!({"force": true})).await).await;
    assert_eq!(d.project.status, "done");
    assert!(d.project.completed_at.is_some());
    assert_eq!(d.items[0].status, "done");
    assert!(d.items[0].completed_at.is_some());
    let all: lh_proto::ProjectList = get(&h, "/v1/projects?status=done").await;
    assert_eq!(all.projects.len(), 1);
}

/// tasks-lists "Delete keeps the items".
#[tokio::test]
async fn delete_keeps_the_items() {
    let h = start().await;
    let p = project(
        &h,
        json!({"outcome": "Сайт", "next_action": "Купить домен"}),
    )
    .await;
    let r = delete(&h, &format!("/v1/projects/{}", p.project.id)).await;
    assert_eq!(r.status(), 200);
    let it: TaskItem = get(&h, &format!("/v1/tasks/{}", p.items[0].id)).await;
    assert_eq!(it.project_id, None);
    let r = h
        .get(&format!("/v1/projects/{}", p.project.id))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 404);
}

/// tasks-lists "Grouped by context".
#[tokio::test]
async fn grouped_by_context() {
    let h = start().await;
    add(
        &h,
        json!({"title": "Позвонить Олегу", "contexts": ["@телефон"]}),
    )
    .await;
    add(&h, json!({"title": "Полить цветы", "contexts": ["@дом"]})).await;
    add(&h, json!({"title": "Подумать о планах"})).await;
    add(
        &h,
        json!({"title": "Ответить Ане", "contexts": ["@телефон", "@компьютер"]}),
    )
    .await;
    let l: NextList = get(&h, "/v1/lists/next").await;
    let names: Vec<Option<&str>> = l.groups.iter().map(|g| g.context.as_deref()).collect();
    assert_eq!(
        names,
        [Some("@дом"), Some("@компьютер"), Some("@телефон"), None]
    );
    assert_eq!(titles(&l.groups[1].items), ["Ответить Ане"]);
    assert_eq!(
        titles(&l.groups[2].items),
        ["Позвонить Олегу", "Ответить Ане"]
    );
    assert_eq!(titles(&l.groups[3].items), ["Подумать о планах"]);
}

/// tasks-lists "Stalled project flagged".
#[tokio::test]
async fn stalled_project_flagged() {
    let h = start().await;
    let a = project(&h, json!({"outcome": "A", "next_action": "a1"})).await;
    let b = project(&h, json!({"outcome": "B"})).await;
    add(
        &h,
        json!({"title": "b1", "list": "waiting", "waiting_on": "Олег", "project_id": b.project.id}),
    )
    .await;
    let c = project(&h, json!({"outcome": "C"})).await;
    add(
        &h,
        json!({"title": "c1", "project_id": c.project.id, "defer_until": "2026-12-20"}),
    )
    .await;
    project(&h, json!({"outcome": "D", "status": "someday"})).await;
    let rows: ProjectRows = get(&h, "/v1/lists/projects?status=all").await;
    let flags: Vec<(&str, bool, u32, u32)> = rows
        .projects
        .iter()
        .map(|r| {
            (
                r.project.outcome.as_str(),
                r.stalled,
                r.next_actions,
                r.waiting,
            )
        })
        .collect();
    assert_eq!(
        flags,
        [
            ("A", false, 1, 0),
            ("B", true, 0, 1),
            ("C", false, 1, 0),
            ("D", false, 0, 0)
        ]
    );
    let n: NowAnswer = get(&h, "/v1/now").await;
    let stalled: Vec<&str> = n
        .stalled_projects
        .iter()
        .map(|p| p.outcome.as_str())
        .collect();
    assert_eq!(stalled, ["B"]);
    assert_eq!(a.items.len(), 1);
}

/// tasks-lists "Waiting sorted and overdue".
#[tokio::test]
async fn waiting_sorted_and_overdue() {
    let h = start().await;
    for (t, d) in [
        ("w1", Some("2026-12-05")),
        ("w2", Some("2026-11-28")),
        ("w3", None),
    ] {
        let mut body = json!({"title": t, "list": "waiting", "waiting_on": "Олег"});
        if let Some(d) = d {
            body["due"] = json!(d);
        }
        add(&h, body).await;
    }
    let w: WaitingList = get(&h, "/v1/lists/waiting").await;
    let rows: Vec<(&str, bool)> = w
        .items
        .iter()
        .map(|r| (r.item.title.as_str(), r.overdue))
        .collect();
    assert_eq!(rows, [("w2", true), ("w1", false), ("w3", false)]);
}

/// tasks-lists "Someday items and projects".
#[tokio::test]
async fn someday_items_and_projects() {
    let h = start().await;
    let it = titled(&h, "Выучить итальянский").await;
    ok::<TaskItem>(
        post(
            &h,
            &format!("/v1/tasks/{}/move", it.id),
            json!({"list": "someday"}),
        )
        .await,
    )
    .await;
    project(&h, json!({"outcome": "Дом у моря", "status": "someday"})).await;
    let s: SomedayList = get(&h, "/v1/lists/someday").await;
    assert_eq!(titles(&s.items), ["Выучить итальянский"]);
    let outcomes: Vec<&str> = s.projects.iter().map(|p| p.outcome.as_str()).collect();
    assert_eq!(outcomes, ["Дом у моря"]);
}

/// tasks-lists "Filter by context, time and energy".
#[tokio::test]
async fn filter_by_context_time_and_energy() {
    let h = start().await;
    for (t, c, m, e) in [
        ("Позвонить Олегу", Some("@телефон"), Some(10), Some("low")),
        ("Позвонить в банк", Some("@телефон"), Some(30), Some("low")),
        ("Написать отчёт", Some("@компьютер"), Some(10), Some("low")),
        ("Обсудить бюджет", Some("@телефон"), Some(10), Some("high")),
        ("Проверить почту", None, None, None),
    ] {
        let mut b = json!({"title": t});
        if let Some(c) = c {
            b["contexts"] = json!([c]);
        }
        if let Some(m) = m {
            b["estimate_min"] = json!(m);
        }
        if let Some(e) = e {
            b["energy"] = json!(e);
        }
        add(&h, b).await;
    }
    let n: NowAnswer = get(
        &h,
        "/v1/now?context=%40%D1%82%D0%B5%D0%BB%D0%B5%D1%84%D0%BE%D0%BD&time=15m&energy=low",
    )
    .await;
    let got: Vec<&str> = n.actions.iter().map(|a| a.item.title.as_str()).collect();
    assert_eq!(got, ["Позвонить Олегу", "Проверить почту"]);
    assert_eq!(n.total, 2);
    assert!(n.actions[1].reasons.contains(&"no estimate".to_string()));
    assert_eq!(n.filters.time_min, Some(15));
    assert_eq!(n.filters.contexts, ["@телефон"]);
}

/// tasks-lists "Due dates first, then age".
#[tokio::test]
async fn due_dates_first_then_age() {
    let h = start().await;
    for (t, d) in [
        ("без срока", None),
        ("через неделю", Some("2026-12-08")),
        ("послезавтра", Some("2026-12-03")),
        ("сегодня", Some("2026-12-01")),
        ("просрочено", Some("2026-11-30")),
    ] {
        let mut b = json!({"title": t});
        if let Some(d) = d {
            b["due"] = json!(d);
        }
        add(&h, b).await;
    }
    let n: NowAnswer = get(&h, "/v1/now?limit=10").await;
    let got: Vec<&str> = n.actions.iter().map(|a| a.item.title.as_str()).collect();
    assert_eq!(
        got,
        [
            "просрочено",
            "сегодня",
            "послезавтра",
            "через неделю",
            "без срока"
        ]
    );
    assert_eq!(n.actions[0].reasons, ["overdue since 2026-11-30"]);
    assert_eq!(n.now, "2026-12-01T09:48:00+03:00");
    // the default limit
    let n: NowAnswer = get(&h, "/v1/now?limit=2").await;
    assert_eq!((n.actions.len(), n.total), (2, 5));
}

/// tasks-lists "Unreadable filter".
#[tokio::test]
async fn unreadable_filter() {
    let h = start().await;
    for q in ["time=soon", "energy=extreme", "limit=x"] {
        let r = h.get(&format!("/v1/now?{q}")).send().await.unwrap();
        let (s, code, _) = error_code(r).await;
        assert_eq!((s, code.as_str()), (400, "invalid_request"), "{q}");
    }
}

/// tasks-lists "Module off".
#[tokio::test]
async fn module_off() {
    let h = start().await;
    let it = titled(&h, "Полить цветы").await;
    let r = patch(
        &h,
        "/v1/settings",
        json!({"modules": {"productivity": {"enabled": false}}}),
    )
    .await;
    assert_eq!(r.status(), 200);
    let r = post(&h, &format!("/v1/tasks/{}/complete", it.id), json!({})).await;
    let (s, code, _) = error_code(r).await;
    assert_eq!((s, code.as_str()), (409, "module_disabled"));
    let l: NextList = get(&h, "/v1/lists/next").await;
    assert!(in_next(&l, "Полить цветы"));
    let n: NowAnswer = get(&h, "/v1/now").await;
    assert_eq!(n.total, 1);
    let r = post(&h, "/v1/tasks", json!({"title": "x"})).await;
    assert_eq!(r.status(), 409);
}

async fn next_change<S, B>(s: &mut S, buf: &mut String) -> TasksChanged
where
    S: futures::Stream<Item = reqwest::Result<B>> + Unpin,
    B: AsRef<[u8]>,
{
    tokio::time::timeout(common::WAIT, async {
        loop {
            if let Some(end) = buf.find("\n\n") {
                let block: String = buf.drain(..end + 2).collect();
                if block.contains("event: tasks_changed") {
                    let data = block
                        .lines()
                        .find_map(|l| l.strip_prefix("data: "))
                        .expect("data line");
                    return serde_json::from_str(data).unwrap();
                }
                continue;
            }
            let chunk = s.next().await.expect("stream ended").unwrap();
            buf.push_str(&String::from_utf8_lossy(chunk.as_ref()));
        }
    })
    .await
    .expect("no tasks_changed event")
}

/// tasks-lists "Events for writes".
#[tokio::test]
async fn events_for_writes() {
    let h = start().await;
    let r = h.get("/v1/tasks/events").send().await.unwrap();
    assert_eq!(r.status(), 200);
    let mut s = r.bytes_stream().boxed();
    let mut buf = String::new();
    let it = titled(&h, "Событие").await;
    ok::<Completed>(post(&h, &format!("/v1/tasks/{}/complete", it.id), json!({})).await).await;
    assert_eq!(
        delete(&h, &format!("/v1/tasks/{}", it.id)).await.status(),
        200
    );
    let a = next_change(&mut s, &mut buf).await;
    let b = next_change(&mut s, &mut buf).await;
    let c = next_change(&mut s, &mut buf).await;
    assert_eq!(
        (a.change.as_str(), a.kind.as_str(), a.id.as_str()),
        ("created", "item", it.id.as_str())
    );
    assert_eq!(
        (b.change.as_str(), b.item.unwrap().status.as_str()),
        ("updated", "done")
    );
    assert_eq!(
        (c.change.as_str(), c.id.as_str()),
        ("deleted", it.id.as_str())
    );
}

/// tasks-lists "Event from clarify accept".
#[tokio::test]
async fn event_from_clarify_accept() {
    let h = start().await;
    let r = h.get("/v1/tasks/events").send().await.unwrap();
    let mut s = r.bytes_stream().boxed();
    let mut buf = String::new();
    let r = post(&h, "/v1/inbox", json!({"text": "купить хлеб"})).await;
    assert_eq!(r.status(), 201);
    let item: lh_proto::InboxItem = r.json().await.unwrap();
    // accept without a model suggestion: the kind is given
    let o: lh_proto::ClarifyOutcome = ok(post(
        &h,
        &format!("/v1/inbox/{}/accept", item.id),
        json!({"edit": {"kind": "action", "next_action": "Купить хлеб"}}),
    )
    .await)
    .await;
    let created = o.item.unwrap();
    let ev = next_change(&mut s, &mut buf).await;
    assert_eq!((ev.change.as_str(), ev.kind.as_str()), ("created", "item"));
    assert_eq!(ev.item.unwrap(), created);
}

fn names(c: &common::Call) -> Vec<String> {
    c.req.tools.iter().map(|t| t.name.clone()).collect()
}

const TOOLS: [&str; 4] = ["tasks_now", "tasks_list", "task_add", "task_update"];

/// tasks-lists "Tools hidden while off".
#[tokio::test]
async fn tools_hidden_while_off() {
    let (h, _) = start_at(OFF, tuesday()).await;
    let t = h.create().await;
    h.say(&t.id, "что сделать сейчас?", Some(M)).await;
    let c = h.calls.next().await;
    let n = names(&c);
    for tool in TOOLS {
        assert!(!n.contains(&tool.to_string()), "{tool} offered: {n:?}");
    }
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
}

/// tasks-lists "What now through the agent".
#[tokio::test]
async fn what_now_through_the_agent() {
    let h = start().await;
    add(
        &h,
        json!({"title": "Позвонить Олегу", "contexts": ["@телефон"], "due": "2026-11-30"}),
    )
    .await;
    add(
        &h,
        json!({"title": "Написать отчёт", "contexts": ["@компьютер"]}),
    )
    .await;
    let t = h.create().await;
    h.say(&t.id, "что сделать сейчас? я на телефоне", Some(M))
        .await;
    let c = h.calls.next().await;
    let n = names(&c);
    for tool in TOOLS {
        assert!(n.contains(&tool.to_string()), "{tool} missing: {n:?}");
    }
    c.call_tools(&[("n1", "tasks_now", json!({"context": "@телефон"}))]);
    let c = h.calls.next().await;
    let (out, err) = c.result("n1");
    assert!(!err, "{out}");
    // untrusted output is wrapped in markers: take the JSON object inside
    let json_part = &out[out.find('{').unwrap()..=out.rfind('}').unwrap()];
    let v: Value = serde_json::from_str(json_part).unwrap_or_else(|e| panic!("{e}: {out}"));
    assert_eq!(v["actions"].as_array().unwrap().len(), 1, "{out}");
    assert_eq!(v["actions"][0]["item"]["title"], "Позвонить Олегу");
    assert_eq!(v["actions"][0]["reasons"][0], "overdue since 2026-11-30");
    c.answer(&["Позвони Олегу"]);
    h.wait_until(&t.id, is_end).await;
}

/// tasks-lists "Complete through the agent".
#[tokio::test]
async fn complete_through_the_agent() {
    let h = start().await;
    let it = titled(&h, "Позвонить Олегу").await;
    let t = h.create().await;
    h.say(&t.id, "отметь звонок Олегу выполненным", Some(M))
        .await;
    let c = h.calls.next().await;
    c.call_tools(&[("u1", "task_update", json!({"id": it.id, "done": true}))]);
    let evs = h
        .wait_event(
            &t.id,
            |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == "u1"),
        )
        .await;
    let details = evs
        .iter()
        .find_map(|e| match &e.kind {
            EventKind::ApprovalRequested { details, .. } => details.clone(),
            _ => None,
        })
        .unwrap_or_default();
    assert_eq!(details, "Завершить задачу: Позвонить Олегу");
    let still: TaskItem = get(&h, &format!("/v1/tasks/{}", it.id)).await;
    assert_eq!(still.status, "next");
    assert_eq!(h.approve(&t.id, "u1", "allow").await, 200);
    let c = h.calls.next().await;
    let (out, err) = c.result("u1");
    assert!(!err, "{out}");
    c.answer(&["Готово"]);
    h.wait_until(&t.id, is_end).await;
    let done: TaskItem = get(&h, &format!("/v1/tasks/{}", it.id)).await;
    assert_eq!(done.status, "done");
}

/// `task_add` approval shows the date computed by code; refuses one change too many.
#[tokio::test]
async fn add_through_the_agent_shows_the_date() {
    let h = start().await;
    let t = h.create().await;
    h.say(&t.id, "добавь купить подарок до пятницы", Some(M))
        .await;
    let c = h.calls.next().await;
    c.call_tools(&[(
        "a1",
        "task_add",
        json!({"title": "Купить подарок", "context": "@город", "due": "до пятницы"}),
    )]);
    let evs = h
        .wait_event(
            &t.id,
            |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == "a1"),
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
        details.contains("Добавить задачу: Купить подарок"),
        "{details}"
    );
    assert!(details.contains("контекст: @город"), "{details}");
    assert!(details.contains("4 дек 2026"), "{details}");
    assert_eq!(h.approve(&t.id, "a1", "allow").await, 200);
    let c = h.calls.next().await;
    let (out, err) = c.result("a1");
    assert!(!err, "{out}");
    c.call_tools(&[(
        "u2",
        "task_update",
        json!({"id": "x", "done": true, "list": "someday"}),
    )]);
    let c = h.calls.next().await;
    let (out, err) = c.result("u2");
    assert!(err, "{out}");
    c.answer(&["ok"]);
    h.wait_until(&t.id, is_end).await;
    let l: lh_proto::TaskList = get(&h, "/v1/tasks?status=next&context=@город").await;
    assert_eq!(due(&l.items[0]), Some("2026-12-04"));
}

/// localization "Approval cards in the UI language": with `ui.language: en` the same approval
/// is in English; the language is read at every use, so a PATCH switches it back at once.
#[tokio::test]
async fn approval_texts_follow_the_language() {
    let h = start_at(&format!("{ON}ui:\n  language: en\n"), tuesday())
        .await
        .0;
    let it = titled(&h, "Позвонить Олегу").await;
    let t = h.create().await;
    h.say(&t.id, "отметь звонок Олегу выполненным", Some(M))
        .await;
    let details = |evs: &[lh_proto::ThreadEvent], id: &str| {
        evs.iter()
            .find_map(|e| match &e.kind {
                EventKind::ApprovalRequested {
                    details, call_id, ..
                } if call_id == id => details.clone(),
                _ => None,
            })
            .unwrap_or_default()
    };
    h.calls
        .next()
        .await
        .call_tools(&[("u1", "task_update", json!({"id": it.id, "done": true}))]);
    let evs = h
        .wait_event(
            &t.id,
            |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == "u1"),
        )
        .await;
    assert_eq!(details(&evs, "u1"), "Complete task: Позвонить Олегу");
    let r = patch(&h, "/v1/settings", json!({"ui": {"language": "ru"}})).await;
    assert_eq!(r.status(), 200);
    assert_eq!(h.approve(&t.id, "u1", "deny").await, 200);
    h.calls.next().await.call_tools(&[(
        "a1",
        "task_add",
        json!({"title": "Купить подарок", "estimate_min": 30}),
    )]);
    let evs = h
        .wait_event(
            &t.id,
            |k| matches!(k, EventKind::ApprovalRequested { call_id, .. } if call_id == "a1"),
        )
        .await;
    assert_eq!(
        details(&evs, "a1"),
        "Добавить задачу: Купить подарок\nсписок: Следующие действия\nоценка: 30 мин"
    );
}

/// localization "Error hints in the UI language": the code stays `module_disabled`, the
/// message follows `ui.language`.
#[tokio::test]
async fn error_hints_follow_the_language() {
    let h = start_at(OFF, tuesday()).await.0;
    let r = post(&h, "/v1/tasks", json!({"title": "x"})).await;
    let (s, code, msg) = error_code(r).await;
    assert_eq!((s, code.as_str()), (409, "module_disabled"));
    assert!(
        msg.starts_with("Модуль «Продуктивность и цели» или нужная его часть выключены"),
        "{msg}"
    );
    let r = patch(&h, "/v1/settings", json!({"ui": {"language": "en"}})).await;
    assert_eq!(r.status(), 200);
    let r = post(&h, "/v1/tasks", json!({"title": "x"})).await;
    let (_, code, msg) = error_code(r).await;
    assert_eq!(code, "module_disabled");
    assert!(
        msg.starts_with("The «Productivity and goals» module or the needed part of it is off"),
        "{msg}"
    );
    // an unknown language is refused and changes nothing
    let r = patch(&h, "/v1/settings", json!({"ui": {"language": "de"}})).await;
    assert_eq!(r.status(), 400);
}
