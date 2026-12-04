//! plan-gantt (change add-gantt) and reflection-flows (change add-reflection-sankey) scenarios
//! over HTTP with a fixed clock, a scripted model and a scripted CalDAV calendar.

use crate::common;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use lh_calendar::fake::{FakeCalDav, FakeSource};
use lh_calendar::{Attendee, CalendarInfo, Event, Status, When};
use lh_platform::calendar::{Access, FakeEventStore};
use lh_platform::secrets::MemoryStore;
use lh_proto::goals::GoalDetail;
use lh_proto::plan::{FlowObservations, FlowsView, MeetingRule, Milestone, PlanChanged, PlanView};
use lh_proto::{ProjectDetail, TaskItem};
use serde_json::{Value, json};

use common::{Calls, is_end};

const WORK: &str = "https://dav.example.com/home/work/";
const SETTINGS: &str = "memory:\n  engine: sqlite\n  extract: false\ntime:\n  tz: Europe/Moscow\ndefault_model: fake/m\nmodules:\n  productivity:\n    enabled: true\n    goals: true\nnudges:\n  weekly_capacity_h: 10\n";

fn at(iso_utc: &str) -> i64 {
    iso_utc.parse::<jiff::Timestamp>().unwrap().as_microsecond()
}

fn timed(title: &str, start: &str, end: &str, attendees: Vec<Attendee>) -> Event {
    Event {
        calendar: WORK.into(),
        uid: format!("{title}@example.com"),
        instance: start.into(),
        title: title.into(),
        location: None,
        when: When::Timed {
            start: start.parse().unwrap(),
            end: end.parse().unwrap(),
        },
        tz: Some("Europe/Moscow".into()),
        status: Status::Confirmed,
        transparency: None,
        recurring: false,
        attendees,
    }
}

struct Env {
    _home: tempfile::TempDir,
    clock: Arc<AtomicI64>,
    _daemon: lhd::Daemon,
    url: String,
    token: String,
    http: reqwest::Client,
    calls: Calls,
}

/// A daemon at 2026-12-01 09:00 Moscow (Tuesday) with a CalDAV calendar holding meetings of
/// the week: «Планёрка» (1 h, Tue), «Плитка для кухни: ремонт» (2 h, Wed), «Созвон» with
/// oleg@build.ru (30 min, Thu) and «Встреча #сайт» (1 h, Fri).
async fn start() -> Env {
    lh_models::init_tls();
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::fs::write(home.path().join("config/settings.yaml"), SETTINGS).unwrap();
    let dav = Arc::new(FakeSource::new(
        vec![CalendarInfo {
            source_id: WORK.into(),
            name: "Work".into(),
            color: None,
        }],
        vec![
            timed(
                "Планёрка",
                "2026-12-01T07:00:00Z",
                "2026-12-01T08:00:00Z",
                vec![],
            ),
            timed(
                "Плитка для кухни: ремонт",
                "2026-12-02T12:00:00Z",
                "2026-12-02T14:00:00Z",
                vec![],
            ),
            timed(
                "Созвон",
                "2026-12-03T09:00:00Z",
                "2026-12-03T09:30:00Z",
                vec![Attendee {
                    name: Some("Олег".into()),
                    email: Some("oleg@build.ru".into()),
                }],
            ),
            timed(
                "Встреча #сайт",
                "2026-12-04T09:00:00Z",
                "2026-12-04T10:00:00Z",
                vec![],
            ),
        ],
    ));
    let backends = lhd::calendar::Backends {
        event_store: Arc::new(FakeEventStore::new(
            Access::NotDetermined,
            Access::FullAccess,
        )),
        secrets: Arc::new(MemoryStore::new()),
        caldav: Arc::new(FakeCalDav::new(dav, "app-password")),
        timing: lhd::calendar::Timing::default(),
    };
    let (model, calls) = common::fake_model();
    let clock = Arc::new(AtomicI64::new(at("2026-12-01T06:00:00Z")));
    let c = clock.clone();
    let mut o = lhd::Options::new(home.path().join("data"), home.path().join("config"), model)
        .with_calendar(backends);
    o.clock = Arc::new(move || c.load(Ordering::SeqCst));
    let daemon = lhd::Daemon::open(o).unwrap();
    let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(lhd::serve(l, daemon.router(), std::future::pending()));
    Env {
        token: daemon.token().to_string(),
        _home: home,
        clock,
        _daemon: daemon,
        url,
        http: reqwest::Client::new(),
        calls,
    }
}

async fn ok<T: serde::de::DeserializeOwned>(r: reqwest::Response) -> T {
    let s = r.status();
    let t = r.text().await.unwrap();
    assert!(s.is_success(), "{s}: {t}");
    serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {t}"))
}

async fn code(r: reqwest::Response) -> (u16, String) {
    let s = r.status().as_u16();
    let t = r.text().await.unwrap();
    let e: lh_proto::ApiError = serde_json::from_str(&t).unwrap_or_else(|e| panic!("{e}: {s} {t}"));
    (s, e.error.code)
}

impl Env {
    async fn send(&self, m: reqwest::Method, path: &str, body: Option<Value>) -> reqwest::Response {
        let mut r = self
            .http
            .request(m, format!("{}{path}", self.url))
            .bearer_auth(&self.token);
        if let Some(b) = body {
            r = r.json(&b);
        }
        r.send().await.unwrap()
    }

    async fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> T {
        ok(self.send(reqwest::Method::GET, path, None).await).await
    }

    async fn post<T: serde::de::DeserializeOwned>(&self, path: &str, body: Value) -> T {
        ok(self.send(reqwest::Method::POST, path, Some(body)).await).await
    }

    async fn patch<T: serde::de::DeserializeOwned>(&self, path: &str, body: Value) -> T {
        ok(self.send(reqwest::Method::PATCH, path, Some(body)).await).await
    }

    async fn task(&self, body: Value) -> TaskItem {
        self.post("/v1/tasks", body).await
    }

    async fn item(&self, id: &str) -> TaskItem {
        self.get(&format!("/v1/tasks/{id}")).await
    }

    async fn connect_calendar(&self) {
        let r = self
            .send(
                reqwest::Method::POST,
                "/v1/calendar/accounts",
                Some(json!({"kind": "caldav", "url": "https://dav.example.com/", "username": "me", "password": "app-password"})),
            )
            .await;
        assert_eq!(r.status(), 201, "{}", r.text().await.unwrap_or_default());
    }

    async fn plan(&self, q: &str) -> PlanView {
        self.get(&format!("/v1/plan?{q}")).await
    }

    /// «Ремонт кухни»: «Замер» (2 days), «Плитка» (due 10 Dec), «Покраска» (16 h, planned
    /// from 3 Dec).
    async fn kitchen(&self) -> (String, TaskItem, TaskItem, TaskItem) {
        let p: ProjectDetail = self
            .post("/v1/projects", json!({"outcome": "Ремонт кухни"}))
            .await;
        let pid = p.project.id;
        let a = self
            .task(json!({"title": "Замер", "project_id": pid, "estimate_min": 960}))
            .await;
        let b = self
            .task(json!({"title": "Плитка", "project_id": pid, "due": "2026-12-10"}))
            .await;
        let c = self
            .task(json!({"title": "Покраска", "project_id": pid, "estimate_min": 960}))
            .await;
        let c: TaskItem = self
            .patch(
                &format!("/v1/tasks/{}", c.id),
                json!({"planned_start": "2026-12-03"}),
            )
            .await;
        (pid, a, b, c)
    }
}

fn bar<'a>(v: &'a PlanView, title: &str) -> &'a lh_proto::plan::PlanBar {
    v.bars
        .iter()
        .find(|b| b.title == title)
        .unwrap_or_else(|| panic!("no bar {title}: {:?}", v.bars))
}

/// plan-gantt "Plan of a task project" and "Weekly overload against the capacity".
#[tokio::test]
async fn plan_of_a_task_project() {
    let e = start().await;
    let (pid, ..) = e.kitchen().await;
    let m: Milestone = e
        .post(
            "/v1/plan/milestones",
            json!({"project_id": pid, "title": "Кухня готова", "date": "2026-12-20"}),
        )
        .await;
    let v = e.plan(&format!("project={pid}")).await;
    assert_eq!(v.today, "2026-12-01");
    let a = bar(&v, "Замер");
    assert_eq!(
        (a.start.as_str(), a.end.as_str(), a.start_from.as_str()),
        ("2026-12-01", "2026-12-02", "today")
    );
    let b = bar(&v, "Плитка");
    assert_eq!(
        (b.start.as_str(), b.end.as_str(), b.status.as_str()),
        ("2026-12-01", "2026-12-10", "active")
    );
    let c = bar(&v, "Покраска");
    assert_eq!(
        (c.start.as_str(), c.end.as_str(), c.start_from.as_str()),
        ("2026-12-03", "2026-12-04", "planned")
    );
    assert!(
        v.milestones
            .iter()
            .any(|x| x.id == m.id && x.date == "2026-12-20" && x.editable)
    );
    // 16 h + 16 h estimated this week against 10 h
    assert_eq!(v.weeks[0].start, "2026-11-30");
    assert_eq!(v.weeks[0].hours, 32.0);
    assert!(v.weeks[0].over);
    assert_eq!(v.capacity_h, 10.0);
    assert!(v.critical.is_empty(), "no dependencies, no chain");
}

/// plan-gantt "Dragging a bar moves start and due together" with «Сделано · Отменить».
#[tokio::test]
async fn dragging_a_bar_moves_start_and_due_together() {
    let e = start().await;
    let (_, _, b, _) = e.kitchen().await;
    let ch: PlanChanged = e
        .patch(
            &format!("/v1/plan/tasks/{}", b.id),
            json!({"planned_start": "2026-12-08", "due": "2026-12-17"}),
        )
        .await;
    let t = ch.task.clone().unwrap();
    assert_eq!(t.planned_start.as_deref(), Some("2026-12-08"));
    assert_eq!(
        t.due.as_ref().and_then(|d| d.value.clone()).as_deref(),
        Some("2026-12-17")
    );
    assert!(ch.summary.contains("Плитка"), "{}", ch.summary);
    let undo = ch.undo_id.expect("undo id");
    let list: lh_proto::UndoList = e.get("/v1/undo").await;
    assert!(
        list.entries
            .iter()
            .any(|x| x.id == undo && x.thread_id.is_empty())
    );
    let _: lh_proto::UndoEntry = e.post(&format!("/v1/undo/{undo}"), json!({})).await;
    let back = e.item(&b.id).await;
    assert_eq!(back.planned_start, None);
    assert_eq!(
        back.due.and_then(|d| d.value).as_deref(),
        Some("2026-12-10")
    );
    // a later change makes the old undo refuse
    let ch: PlanChanged = e
        .patch(
            &format!("/v1/plan/tasks/{}", b.id),
            json!({"planned_start": "2026-12-02"}),
        )
        .await;
    let _: PlanChanged = e
        .patch(
            &format!("/v1/plan/tasks/{}", b.id),
            json!({"planned_start": "2026-12-03"}),
        )
        .await;
    let (s, c) = code(
        e.send(
            reqwest::Method::POST,
            &format!("/v1/undo/{}", ch.undo_id.unwrap()),
            Some(json!({})),
        )
        .await,
    )
    .await;
    assert_eq!((s, c.as_str()), (409, "undo_conflict"));
}

/// plan-gantt "Dragging the edge changes only the due date".
#[tokio::test]
async fn dragging_the_edge_changes_only_the_due_date() {
    let e = start().await;
    let (_, _, _, c) = e.kitchen().await;
    let ch: PlanChanged = e
        .patch(
            &format!("/v1/plan/tasks/{}", c.id),
            json!({"due": "2026-12-11"}),
        )
        .await;
    let t = ch.task.unwrap();
    assert_eq!(t.planned_start.as_deref(), Some("2026-12-03"), "start kept");
    assert_eq!(t.due.and_then(|d| d.value).as_deref(), Some("2026-12-11"));
    // the due date may not come before the start
    let (s, _) = code(
        e.send(
            reqwest::Method::PATCH,
            &format!("/v1/plan/tasks/{}", c.id),
            Some(json!({"planned_start": "2026-12-12", "due": "2026-12-11"})),
        )
        .await,
    )
    .await;
    assert_eq!(s, 400);
}

/// plan-gantt "A dependency loop is refused" and "Blocked items are warned".
#[tokio::test]
async fn dependency_loop_is_refused_and_blocked_items_warned() {
    let e = start().await;
    let (pid, a, b, c) = e.kitchen().await;
    let ch: PlanChanged = e
        .post(
            "/v1/plan/links",
            json!({"task_id": c.id, "blocked_by": a.id}),
        )
        .await;
    // «Покраска» starts on 3 Dec, after «Замер» (1–2 Dec) ends
    assert_eq!(ch.warnings, vec!["blocked"]);
    // «Плитка» starts today, before «Покраска» ends
    let ch: PlanChanged = e
        .post(
            "/v1/plan/links",
            json!({"task_id": b.id, "blocked_by": c.id}),
        )
        .await;
    assert_eq!(ch.warnings, vec!["blocked", "starts_before_blocker"]);
    let (s, c2) = code(
        e.send(
            reqwest::Method::POST,
            "/v1/plan/links",
            Some(json!({"task_id": a.id, "blocked_by": b.id})),
        )
        .await,
    )
    .await;
    assert_eq!((s, c2.as_str()), (409, "dependency_cycle"));
    let v = e.plan(&format!("project={pid}")).await;
    assert_eq!(v.links.len(), 2);
    assert!(bar(&v, "Покраска").blocked);
    assert_eq!(v.critical.len(), 3, "{:?}", v.critical);
    // removing a link is undoable
    let rm: PlanChanged = ok(e
        .send(
            reqwest::Method::POST,
            "/v1/plan/links/remove",
            Some(json!({"task_id": b.id, "blocked_by": c.id})),
        )
        .await)
    .await;
    assert!(e.item(&b.id).await.blocked_by.is_empty());
    let _: lh_proto::UndoEntry = e
        .post(&format!("/v1/undo/{}", rm.undo_id.unwrap()), json!({}))
        .await;
    assert_eq!(e.item(&b.id).await.blocked_by, vec![c.id.clone()]);
}

/// plan-gantt "Model-inferred links need confirmation".
#[tokio::test]
async fn model_inferred_links_need_confirmation() {
    let e = start().await;
    let (pid, a, b, _) = e.kitchen().await;
    let r = e.send(reqwest::Method::POST, "/v1/threads", None).await;
    let t: lh_proto::Thread = ok(r).await;
    let _ = e
        .send(
            reqwest::Method::POST,
            &format!("/v1/threads/{}/messages", t.id),
            Some(json!({"text": "плитку кладём после замера", "model": "fake/m"})),
        )
        .await;
    let call = e.calls.next().await;
    assert!(call.req.tools.iter().any(|x| x.name == "plan_link_propose"));
    call.call_tools(&[(
        "p1",
        "plan_link_propose",
        json!({"task_id": b.id, "blocked_by": a.id, "reason": "сначала замер"}),
    )]);
    let call = e.calls.next().await;
    let (out, err) = call.result("p1");
    assert!(!err, "{out}");
    call.answer(&["Предложил связь."]);
    let v = e.plan(&format!("project={pid}")).await;
    assert_eq!(v.links.len(), 1);
    assert_eq!(v.links[0].status, "proposed");
    assert!(
        e.item(&b.id).await.blocked_by.is_empty(),
        "nothing changed yet"
    );
    assert!(!bar(&v, "Плитка").blocked);
    let _: PlanChanged = e
        .post(
            "/v1/plan/links/proposals/confirm",
            json!({"task_id": b.id, "blocked_by": a.id}),
        )
        .await;
    let v = e.plan(&format!("project={pid}")).await;
    assert_eq!(v.links.len(), 1);
    assert_eq!(v.links[0].status, "confirmed");
    assert_eq!(e.item(&b.id).await.blocked_by, vec![a.id.clone()]);
}

/// plan-gantt "A proposed loop is refused" and "Reject a proposal".
#[tokio::test]
async fn proposals_are_checked_and_rejected() {
    let e = start().await;
    let (pid, a, b, c) = e.kitchen().await;
    let _: PlanChanged = e
        .post(
            "/v1/plan/links",
            json!({"task_id": b.id, "blocked_by": a.id}),
        )
        .await;
    let (s, k) = code(
        e.send(
            reqwest::Method::POST,
            "/v1/plan/links/proposals",
            Some(json!({"task_id": a.id, "blocked_by": b.id})),
        )
        .await,
    )
    .await;
    assert_eq!((s, k.as_str()), (409, "dependency_cycle"));
    let r = e
        .send(
            reqwest::Method::POST,
            "/v1/plan/links/proposals",
            Some(json!({"task_id": c.id, "blocked_by": a.id})),
        )
        .await;
    assert_eq!(r.status(), 201);
    let r = e
        .send(
            reqwest::Method::POST,
            "/v1/plan/links/proposals/reject",
            Some(json!({"task_id": c.id, "blocked_by": a.id})),
        )
        .await;
    assert_eq!(r.status(), 200);
    let v = e.plan(&format!("project={pid}")).await;
    assert!(v.links.iter().all(|l| l.status == "confirmed"));
}

/// plan-gantt "Milestones and key results move on the plan" with undo.
#[tokio::test]
async fn milestones_and_key_results_move_with_undo() {
    let e = start().await;
    let (pid, ..) = e.kitchen().await;
    let g: GoalDetail = e
        .post(
            "/v1/goals",
            json!({"title": "Кухня к Новому году", "target": "2026-12-31", "project_ids": [pid],
                   "key_results": [{"title": "Плитка уложена", "kind": "milestone"}]}),
        )
        .await;
    let kr = g.key_results[0].kr.id.clone();
    let m: Milestone = e
        .post(
            "/v1/plan/milestones",
            json!({"project_id": pid, "title": "Замер готов", "date": "2026-12-05"}),
        )
        .await;
    let ch: PlanChanged = e
        .patch(
            &format!("/v1/plan/milestones/{}", m.id),
            json!({"date": "2026-12-07"}),
        )
        .await;
    let v = e.plan(&format!("goal={}", g.goal.id)).await;
    assert!(
        v.milestones
            .iter()
            .any(|x| x.id == m.id && x.date == "2026-12-07")
    );
    let k = v.milestones.iter().find(|x| x.id == kr).unwrap();
    assert_eq!(
        (k.kind.as_str(), k.date.as_str()),
        ("key_result", "2026-12-31")
    );
    assert!(
        v.milestones
            .iter()
            .any(|x| x.kind == "goal_target" && x.date == "2026-12-31")
    );
    assert_eq!(bar(&v, "Кухня к Новому году").kind, "goal");
    let _: lh_proto::UndoEntry = e
        .post(&format!("/v1/undo/{}", ch.undo_id.unwrap()), json!({}))
        .await;
    let k2: PlanChanged = e
        .patch(
            &format!("/v1/plan/key-results/{kr}"),
            json!({"due_date": "2026-12-15"}),
        )
        .await;
    let v = e.plan(&format!("goal={}", g.goal.id)).await;
    assert!(
        v.milestones
            .iter()
            .any(|x| x.id == m.id && x.date == "2026-12-05")
    );
    assert!(
        v.milestones
            .iter()
            .any(|x| x.id == kr && x.date == "2026-12-15")
    );
    let _: lh_proto::UndoEntry = e
        .post(&format!("/v1/undo/{}", k2.undo_id.unwrap()), json!({}))
        .await;
    let v = e.plan(&format!("goal={}", g.goal.id)).await;
    assert!(
        v.milestones
            .iter()
            .any(|x| x.id == kr && x.date == "2026-12-31")
    );
}

/// plan-gantt "Calendar meetings as milestones": a meeting whose title names the project.
#[tokio::test]
async fn calendar_meetings_as_milestones() {
    let e = start().await;
    e.connect_calendar().await;
    let (pid, ..) = e.kitchen().await;
    let v = e.plan(&format!("project={pid}")).await;
    let m: Vec<(&str, &str, Option<&str>)> = v
        .milestones
        .iter()
        .filter(|m| m.kind == "meeting")
        .map(|m| (m.title.as_str(), m.date.as_str(), m.time.as_deref()))
        .collect();
    assert_eq!(
        m,
        vec![("Плитка для кухни: ремонт", "2026-12-02", Some("15:00"))]
    );
    // meetings count as hours of the week, not against the capacity
    assert_eq!(v.weeks[0].meeting_hours, 4.5);
}

/// plan-gantt "Plan needs the productivity module" and unknown scopes.
#[tokio::test]
async fn plan_errors() {
    let e = start().await;
    let (s, _) = code(
        e.send(reqwest::Method::GET, "/v1/plan?project=nope", None)
            .await,
    )
    .await;
    assert_eq!(s, 404);
    let (s, _) = code(e.send(reqwest::Method::GET, "/v1/plan", None).await).await;
    assert_eq!(s, 400);
    let (_, a, ..) = e.kitchen().await;
    let (s, _) = code(
        e.send(
            reqwest::Method::PATCH,
            &format!("/v1/plan/tasks/{}", a.id),
            Some(json!({"planned_start": "завтра"})),
        )
        .await,
    )
    .await;
    assert_eq!(s, 400, "plan dates are YYYY-MM-DD only");
}

// ------------------------------------------------------------------ flows

fn link(f: &lh_proto::plan::Flows, s: &str, t: &str) -> Option<f64> {
    f.links
        .iter()
        .find(|l| l.source == s && l.target == t)
        .map(|l| l.value)
}

/// reflection-flows "Flows of a week", "Meetings are bound to projects by rules" and
/// "A binding is remembered".
#[tokio::test]
async fn flows_of_a_week_with_remembered_binding() {
    let e = start().await;
    e.connect_calendar().await;
    let (pid, a, ..) = e.kitchen().await;
    let site: ProjectDetail = e.post("/v1/projects", json!({"outcome": "Сайт"})).await;
    let _: GoalDetail = e
        .post(
            "/v1/goals",
            json!({"title": "Кухня к НГ", "area": "personal", "target": "2026-12-31", "project_ids": [pid]}),
        )
        .await;
    let _: Value = e
        .post(&format!("/v1/tasks/{}/complete", a.id), json!({}))
        .await;
    let v: FlowsView = e.get("/v1/flows?period=week&measure=hours").await;
    let f = &v.current;
    assert_eq!(
        (f.from.as_str(), f.to.as_str()),
        ("2026-11-30", "2026-12-06")
    );
    // the kitchen meeting by name, the #сайт meeting by tag; Планёрка and Созвон unassigned
    let kitchen = format!("project:tp:{pid}");
    assert_eq!(link(f, &kitchen, "activity:meetings"), Some(2.0));
    assert_eq!(link(f, &kitchen, "activity:tasks"), Some(16.0));
    assert_eq!(link(f, "period", "area:personal"), Some(18.0));
    assert_eq!(
        link(
            f,
            &format!("project:tp:{}", site.project.id),
            "activity:meetings"
        ),
        Some(1.0)
    );
    assert_eq!(link(f, "project:none", "activity:meetings"), Some(1.5));
    let un: Vec<&str> = v.unassigned.iter().map(|u| u.title.as_str()).collect();
    assert_eq!(un, vec!["Планёрка", "Созвон"]);
    assert_eq!(v.unassigned[1].attendees, 1);
    let body = serde_json::to_string(&v).unwrap();
    assert!(
        !body.contains("Олег") && !body.contains("oleg@"),
        "people stay out of flows"
    );
    // «Привязать»: remember the title rule
    let r: MeetingRule = e
        .post(
            "/v1/flows/rules",
            json!({"kind": "title", "value": "Планёрка", "project": format!("tp:{}", site.project.id)}),
        )
        .await;
    assert_eq!(r.value, "планерка");
    let _: MeetingRule = e
        .post(
            "/v1/flows/rules",
            json!({"kind": "attendee", "value": "oleg@build.ru", "project": format!("tp:{pid}")}),
        )
        .await;
    let v: FlowsView = e.get("/v1/flows?period=week&measure=hours").await;
    assert!(v.unassigned.is_empty(), "{:?}", v.unassigned);
    assert_eq!(
        link(
            &v.current,
            &format!("project:tp:{}", site.project.id),
            "activity:meetings"
        ),
        Some(2.0)
    );
    assert_eq!(link(&v.current, &kitchen, "activity:meetings"), Some(2.5));
    // counts and the goal view
    let c: FlowsView = e.get("/v1/flows?period=week&measure=count").await;
    assert_eq!(
        c.current
            .totals
            .iter()
            .find(|t| t.kind == "meetings")
            .unwrap()
            .count,
        4
    );
    let g: FlowsView = e.get("/v1/flows?period=week&measure=hours&view=goal").await;
    assert!(
        g.current.links.iter().any(|l| l.source == kitchen
            && l.target.starts_with("goal:")
            && l.target != "goal:none")
    );
    // rules list and delete
    let rules: lh_proto::plan::MeetingRules = e.get("/v1/flows/rules").await;
    assert_eq!(rules.rules.len(), 2);
    let r = e
        .send(
            reqwest::Method::DELETE,
            &format!("/v1/flows/rules/{}", r.id),
            None,
        )
        .await;
    assert_eq!(r.status(), 204);
}

/// reflection-flows "Compare two periods" and "Periods".
#[tokio::test]
async fn compare_two_periods() {
    let e = start().await;
    let (_, a, b, _) = e.kitchen().await;
    let _: Value = e
        .post(&format!("/v1/tasks/{}/complete", a.id), json!({}))
        .await;
    // a week later
    e.clock.store(at("2026-12-08T06:00:00Z"), Ordering::SeqCst);
    let _: Value = e
        .post(&format!("/v1/tasks/{}/complete", b.id), json!({}))
        .await;
    let v: FlowsView = e
        .get("/v1/flows?period=week&measure=count&compare=previous")
        .await;
    assert_eq!(v.current.from, "2026-12-07");
    assert_eq!(v.current.total, 1.0);
    let p = v.previous.expect("previous");
    assert_eq!(
        (p.from.as_str(), p.to.as_str()),
        ("2026-11-30", "2026-12-06")
    );
    assert_eq!(p.total, 1.0);
    let m: FlowsView = e.get("/v1/flows?period=month&measure=count").await;
    assert_eq!(m.current.label, "Декабрь 2026");
    assert_eq!(m.current.total, 2.0);
    let (s, _) = code(
        e.send(reqwest::Method::GET, "/v1/flows?period=year", None)
            .await,
    )
    .await;
    assert_eq!(s, 400);
    let c: FlowsView = e
        .get("/v1/flows?period=custom&from=2026-12-01&to=2026-12-02&measure=count")
        .await;
    assert_eq!(c.current.total, 1.0);
}

/// reflection-flows "Observations use computed numbers only".
#[tokio::test]
async fn observations_use_computed_numbers_only() {
    let e = start().await;
    let (_, a, ..) = e.kitchen().await;
    let _: Value = e
        .post(&format!("/v1/tasks/{}/complete", a.id), json!({}))
        .await;
    let fut = {
        let url = format!("{}/v1/flows/observations?period=week&measure=hours", e.url);
        let http = e.http.clone();
        let token = e.token.clone();
        tokio::spawn(async move { http.post(url).bearer_auth(token).send().await.unwrap() })
    };
    let c = e.calls.next().await;
    let facts = c
        .req
        .messages
        .last()
        .map(|m| format!("{m:?}"))
        .unwrap_or_default();
    assert!(facts.contains("16"), "{facts}");
    c.answer(&["Почти всё время — 99 ч — ушло в кухню."]);
    let o: FlowObservations = ok(fut.await.unwrap()).await;
    assert_eq!(o.source, "template", "an invented number falls back");
    assert!(o.text.contains("16 ч"), "{}", o.text);
    // a faithful answer is kept
    let fut = {
        let url = format!("{}/v1/flows/observations?period=week&measure=hours", e.url);
        let http = e.http.clone();
        let token = e.token.clone();
        tokio::spawn(async move { http.post(url).bearer_auth(token).send().await.unwrap() })
    };
    let c = e.calls.next().await;
    c.answer(&["Вся неделя (16 ч) ушла в «Ремонт кухни». Что из этого было главным?"]);
    let o: FlowObservations = ok(fut.await.unwrap()).await;
    assert_eq!(o.source, "model");
    let _ = is_end;
}
