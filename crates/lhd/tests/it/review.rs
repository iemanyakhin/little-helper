//! weekly-review scenarios over HTTP with a fixed clock, a scripted model, a scripted calendar
//! and a fake Telegram channel: steps computed by code, proposals applied only on accept,
//! phrasing and the plain fallback, continuing and abandoning reviews, the module and part
//! gates, the goals step, and the scheduled job (Sunday 18:00, missed runs, Telegram prompt).

use crate::common;

use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use futures::StreamExt;
use futures::future::BoxFuture;
use lh_calendar::fake::{FakeCalDav, FakeSource};
use lh_calendar::{CalendarInfo, Event, Status, When};
use lh_platform::calendar::{Access, FakeEventStore};
use lh_platform::secrets::MemoryStore;
use lh_proto::brief::{Brief, JobList};
use lh_proto::review::{Review, ReviewList, ReviewReady};
use lh_proto::{ProjectDetail, TaskItem};
use lhd::brief::BriefChannel;
use serde_json::{Value, json};

use common::Calls;

const WORK: &str = "https://dav.example.com/home/work/";
const BASE: &str = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\n";

fn yaml(model: bool, on: bool, extra: &str) -> String {
    let mut s = BASE.to_string();
    if model {
        s.push_str("default_model: fake/m\n");
    }
    if on {
        s.push_str("modules:\n  productivity:\n    enabled: true\n");
    }
    s.push_str(extra);
    s
}

fn at(iso_utc: &str) -> i64 {
    iso_utc.parse::<jiff::Timestamp>().unwrap().as_microsecond()
}

/// Sunday 2026-12-06 17:00 Europe/Moscow.
fn sunday_17() -> i64 {
    at("2026-12-06T14:00:00Z")
}

/// Records the texts it was asked to send.
#[derive(Default)]
struct FakeTelegram(Mutex<Vec<String>>);

impl BriefChannel for FakeTelegram {
    fn send<'a>(&'a self, brief: &'a Brief) -> BoxFuture<'a, Result<(), String>> {
        self.0.lock().unwrap().push(brief.text.clone());
        Box::pin(async { Ok(()) })
    }

    fn send_text<'a>(&'a self, text: &'a str) -> BoxFuture<'a, Result<(), String>> {
        self.0.lock().unwrap().push(text.to_string());
        Box::pin(async { Ok(()) })
    }
}

struct Env {
    _home: tempfile::TempDir,
    clock: Arc<AtomicI64>,
    daemon: lhd::Daemon,
    url: String,
    token: String,
    http: reqwest::Client,
    calls: Calls,
}

fn timed(title: &str, start: &str, end: &str) -> Event {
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
        attendees: Vec::new(),
    }
}

async fn open(settings: &str, now: i64, telegram: Option<Arc<dyn BriefChannel>>) -> Env {
    lh_models::init_tls();
    let home = tempfile::tempdir().unwrap();
    write_settings(home.path(), settings);
    let dav = Arc::new(FakeSource::new(
        vec![CalendarInfo {
            source_id: WORK.into(),
            name: "Work".into(),
            color: None,
        }],
        vec![
            timed(
                "Сегодняшнее",
                "2026-12-06T15:00:00Z",
                "2026-12-06T16:00:00Z",
            ),
            timed("Стоматолог", "2026-12-08T12:00:00Z", "2026-12-08T13:00:00Z"),
            timed("Далёкое", "2026-12-20T12:00:00Z", "2026-12-20T13:00:00Z"),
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
    let clock = Arc::new(AtomicI64::new(now));
    let c = clock.clone();
    let mut o = lhd::Options::new(home.path().join("data"), home.path().join("config"), model)
        .with_calendar(backends);
    o.clock = Arc::new(move || c.load(Ordering::SeqCst));
    o.brief_telegram = telegram;
    let daemon = lhd::Daemon::open(o).unwrap();
    let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(lhd::serve(l, daemon.router(), std::future::pending()));
    Env {
        token: daemon.token().to_string(),
        _home: home,
        clock,
        daemon,
        url,
        http: reqwest::Client::new(),
        calls,
    }
}

fn write_settings(home: &Path, settings: &str) {
    std::fs::create_dir_all(home.join("config")).unwrap();
    std::fs::write(home.join("config/settings.yaml"), settings).unwrap();
}

impl Env {
    fn get(&self, path: &str) -> reqwest::RequestBuilder {
        self.http
            .get(format!("{}{path}", self.url))
            .bearer_auth(&self.token)
    }

    async fn post(&self, path: &str, body: Value) -> reqwest::Response {
        self.http
            .post(format!("{}{path}", self.url))
            .bearer_auth(&self.token)
            .json(&body)
            .send()
            .await
            .unwrap()
    }

    fn set_clock(&self, us: i64) {
        self.clock.store(us, Ordering::SeqCst);
    }

    fn settings(&self, s: &str) {
        let p = self.daemon.threads().settings().path().to_path_buf();
        std::fs::write(p, s).unwrap();
    }

    async fn task(&self, body: Value) -> TaskItem {
        ok(self.post("/v1/tasks", body).await).await
    }

    async fn item(&self, id: &str) -> TaskItem {
        ok(self.get(&format!("/v1/tasks/{id}")).send().await.unwrap()).await
    }

    async fn start(&self, body: Value) -> reqwest::Response {
        self.post("/v1/reviews", body).await
    }

    async fn accept(&self, r: &Review, pid: &str, body: Value) -> reqwest::Response {
        self.post(
            &format!("/v1/reviews/{}/proposals/{pid}/accept", r.id),
            body,
        )
        .await
    }

    async fn connect_calendar(&self) {
        let r = self
            .post(
                "/v1/calendar/accounts",
                json!({"kind": "caldav", "url": "https://dav.example.com/", "username": "me", "password": "app-password"}),
            )
            .await;
        assert_eq!(r.status(), 201, "{}", r.text().await.unwrap_or_default());
    }

    /// Overdue, due next week and far actions, a waiting item, a stalled and a busy project,
    /// a someday item, an Inbox item.
    async fn seed(&self) -> Seed {
        let late = self
            .task(json!({"title": "Оплатить счёт", "due": "2026-12-01"}))
            .await;
        let soon = self
            .task(json!({"title": "Отправить отчёт", "due": "2026-12-09T18:00:00+03:00"}))
            .await;
        self.task(json!({"title": "Продлить страховку", "due": "2026-12-25"}))
            .await;
        let waiting = self
            .task(json!({"title": "Прислать смету", "list": "waiting", "waiting_on": "Олег", "due": "2026-12-04"}))
            .await;
        let stalled: ProjectDetail = ok(self
            .post("/v1/projects", json!({"outcome": "Ремонт на кухне"}))
            .await)
        .await;
        let _busy: ProjectDetail = ok(self
            .post(
                "/v1/projects",
                json!({"outcome": "Отпуск", "next_action": "Выбрать даты"}),
            )
            .await)
        .await;
        let someday = self
            .task(json!({"title": "Выучить испанский", "list": "someday"}))
            .await;
        let r = self
            .post("/v1/inbox", json!({"text": "купить лампочки"}))
            .await;
        assert_eq!(r.status(), 201);
        Seed {
            late,
            soon,
            waiting,
            stalled: stalled.project.id,
            someday,
        }
    }
}

struct Seed {
    late: TaskItem,
    soon: TaskItem,
    waiting: TaskItem,
    stalled: String,
    someday: TaskItem,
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

fn step<'a>(r: &'a Review, id: &str) -> &'a lh_proto::review::ReviewStep {
    r.steps.iter().find(|s| s.id == id).unwrap()
}

fn titles(r: &Review, id: &str) -> Vec<String> {
    step(r, id)
        .entries
        .iter()
        .map(|e| e.title.clone())
        .collect()
}

/// The proposal of `kind` on the entry with `entry_id`.
fn pid(r: &Review, entry_id: &str, kind: &str) -> String {
    r.steps
        .iter()
        .flat_map(|s| &s.entries)
        .find(|e| e.id == entry_id)
        .and_then(|e| e.proposals.iter().find(|p| p.kind == kind))
        .map(|p| p.id.clone())
        .unwrap_or_else(|| panic!("no {kind} for {entry_id}"))
}

fn status_of(r: &Review, pid: &str) -> String {
    r.steps
        .iter()
        .flat_map(|s| &s.entries)
        .flat_map(|e| &e.proposals)
        .find(|p| p.id == pid)
        .unwrap()
        .status
        .clone()
}

/// weekly-review "Steps computed by code" and "Plain text without a model".
#[tokio::test]
async fn review_steps_computed_by_code() {
    let e = open(
        &yaml(
            false,
            false,
            "modules:\n  productivity:\n    enabled: true\n    goals: false\n",
        ),
        sunday_17(),
        None,
    )
    .await;
    e.seed().await;
    e.connect_calendar().await;
    let r = e.start(json!({})).await;
    assert_eq!(r.status(), 201);
    let r: Review = r.json().await.unwrap();
    assert_eq!((r.status.as_str(), r.trigger.as_str()), ("open", "manual"));
    let ids: Vec<&str> = r.steps.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "inbox", "actions", "waiting", "projects", "someday", "calendar"
        ],
        "no goals step while the part is off"
    );
    assert_eq!(titles(&r, "inbox"), ["купить лампочки"]);
    assert_eq!(
        step(&r, "inbox").note.as_deref(),
        Some("Во «Входящих» 1, самому старому 0 дн.")
    );
    assert_eq!(titles(&r, "actions"), ["Оплатить счёт", "Отправить отчёт"]);
    assert_eq!(titles(&r, "waiting"), ["Прислать смету"]);
    assert_eq!(titles(&r, "projects"), ["Ремонт на кухне"]);
    assert_eq!(titles(&r, "someday"), ["Выучить испанский"]);
    assert_eq!(
        titles(&r, "calendar"),
        ["Стоматолог"],
        "next 7 days from tomorrow"
    );
    // no model: the plain summary, the reason kept
    assert_eq!(r.source, "template");
    assert!(r.fallback.as_deref().unwrap().contains("no model"));
    assert!(
        r.intro.starts_with("Итоги недели, 6 декабря."),
        "{}",
        r.intro
    );
    assert!(
        r.intro.contains("Просрочено: 1, срок на неделе: 1."),
        "{}",
        r.intro
    );
    // nothing changed by the review itself
    assert_eq!(r.outcome.accepted, 0);
    let got: Review = ok(e
        .get(&format!("/v1/reviews/{}", r.id))
        .send()
        .await
        .unwrap())
    .await;
    assert_eq!(got, r);
    let cur: Review = ok(e.get("/v1/reviews/current").send().await.unwrap()).await;
    assert_eq!(cur.id, r.id);
}

/// weekly-review "Summary phrased by the model in the tone".
#[tokio::test]
async fn summary_phrased_by_the_model() {
    let e = open(
        &yaml(true, true, "nudges:\n  tone: coach\n"),
        sunday_17(),
        None,
    )
    .await;
    e.seed().await;
    let req = e.start(json!({}));
    let answer = async {
        let call = e.calls.next().await;
        let system = call.req.system.clone().unwrap();
        assert!(system.contains("coach"), "{system}");
        assert!(system.contains("never shame"), "{system}");
        let (_, user) = call.messages().pop().unwrap();
        assert!(user.contains("Во «Входящих»: 1."), "{user}");
        call.answer(&["Что из 1 просроченного сделано? Что ждёт на неделе?"]);
    };
    let (r, ()) = tokio::join!(req, answer);
    let r: Review = ok(r).await;
    assert_eq!((r.source.as_str(), r.tone.as_str()), ("model", "coach"));
    assert!(r.intro.starts_with("Что из 1"), "{}", r.intro);
    // an invented number falls back to the plain text
    let req = e.start(json!({"fresh": true}));
    let answer = async {
        e.calls.next().await.answer(&["У вас 42 дела."]);
    };
    let (r, ()) = tokio::join!(req, answer);
    let r: Review = ok(r).await;
    assert_eq!(r.source, "template");
    assert!(r.fallback.as_deref().unwrap().contains("42"));
}

/// weekly-review "Proposals change nothing until accepted" and "Outcome is stored".
#[tokio::test]
async fn accepted_proposals_are_applied_and_recorded() {
    let e = open(&yaml(false, true, ""), sunday_17(), None).await;
    let s = e.seed().await;
    let r: Review = ok(e.start(json!({})).await).await;
    // complete the overdue action
    let p = pid(&r, &s.late.id, "complete");
    let r: Review = ok(e.accept(&r, &p, json!({})).await).await;
    assert_eq!(e.item(&s.late.id).await.status, "done");
    assert_eq!(status_of(&r, &p), "accepted");
    assert_eq!(
        status_of(&r, &pid(&r, &s.late.id, "defer")),
        "skipped",
        "the alternatives are closed"
    );
    // accepting again is a conflict
    assert_eq!(
        error_code(e.accept(&r, &p, json!({})).await).await,
        (409, "conflict".into())
    );
    // defer the action due next week by the proposed date (a week from today)
    let p = pid(&r, &s.soon.id, "defer");
    let r: Review = ok(e.accept(&r, &p, json!({})).await).await;
    let it = e.item(&s.soon.id).await;
    assert_eq!(it.due.unwrap().value.as_deref(), Some("2026-12-13"));
    // the waiting follow-up moves to a date given as a phrase
    let p = pid(&r, &s.waiting.id, "defer");
    let r: Review = ok(e.accept(&r, &p, json!({"date": "2026-12-10"})).await).await;
    assert_eq!(
        e.item(&s.waiting.id).await.due.unwrap().value.as_deref(),
        Some("2026-12-10")
    );
    // a project's next action needs a title
    let p = pid(&r, &s.stalled, "next_action");
    assert_eq!(
        error_code(e.accept(&r, &p, json!({})).await).await,
        (400, "invalid_request".into())
    );
    let r: Review = ok(e
        .accept(&r, &p, json!({"title": "Позвонить мастеру"}))
        .await)
    .await;
    let created = r
        .steps
        .iter()
        .flat_map(|s| &s.entries)
        .flat_map(|e| &e.proposals)
        .find(|x| x.id == p)
        .unwrap()
        .result
        .clone()
        .unwrap();
    let it = e.item(&created).await;
    assert_eq!(
        (it.title.as_str(), it.project_id.as_deref()),
        ("Позвонить мастеру", Some(s.stalled.as_str()))
    );
    // a someday item becomes a next action; the rest is skipped
    let p = pid(&r, &s.someday.id, "next_action");
    let r: Review = ok(e.accept(&r, &p, json!({})).await).await;
    assert_eq!(e.item(&s.someday.id).await.status, "next");
    let r: Review = ok(e
        .post(
            &format!("/v1/reviews/{}/steps/actions/done", r.id),
            json!({}),
        )
        .await)
    .await;
    assert!(step(&r, "actions").done);
    let r: Review = ok(e
        .post(&format!("/v1/reviews/{}/complete", r.id), json!({}))
        .await)
    .await;
    assert_eq!(r.status, "done");
    assert!(r.completed_at.is_some());
    let o = &r.outcome;
    assert_eq!(
        (
            o.accepted,
            o.completed,
            o.deferred,
            o.next_actions,
            o.dropped
        ),
        (5, 1, 2, 2, 0)
    );
    // done reviews take no more changes
    assert_eq!(
        error_code(e.accept(&r, "1", json!({})).await).await,
        (409, "conflict".into())
    );
    let l: ReviewList = ok(e.get("/v1/reviews?status=done").send().await.unwrap()).await;
    assert_eq!(l.reviews.len(), 1);
    assert_eq!(
        error_code(e.get("/v1/reviews/current").send().await.unwrap()).await,
        (404, "not_found".into())
    );
}

/// weekly-review "Drop and skip".
#[tokio::test]
async fn drop_and_skip() {
    let e = open(&yaml(false, true, ""), sunday_17(), None).await;
    let s = e.seed().await;
    let r: Review = ok(e.start(json!({})).await).await;
    let p = pid(&r, &s.late.id, "drop");
    let r: Review = ok(e.accept(&r, &p, json!({})).await).await;
    assert_eq!(e.item(&s.late.id).await.status, "trashed");
    let p = pid(&r, &s.stalled, "drop");
    let r: Review = ok(e.accept(&r, &p, json!({})).await).await;
    let pr: ProjectDetail = ok(e
        .get(&format!("/v1/projects/{}", s.stalled))
        .send()
        .await
        .unwrap())
    .await;
    assert_eq!(pr.project.status, "dropped");
    let p = pid(&r, &s.soon.id, "complete");
    let r: Review = ok(e
        .post(
            &format!("/v1/reviews/{}/proposals/{p}/skip", r.id),
            json!({}),
        )
        .await)
    .await;
    assert_eq!(status_of(&r, &p), "skipped");
    assert_eq!(
        e.item(&s.soon.id).await.status,
        "next",
        "skip changes nothing"
    );
    assert_eq!((r.outcome.dropped, r.outcome.skipped), (2, 1));
}

/// weekly-review "Open review is continued".
#[tokio::test]
async fn open_review_is_continued_and_fresh_abandons() {
    let e = open(&yaml(false, true, ""), sunday_17(), None).await;
    let a: Review = ok(e.start(json!({})).await).await;
    let r = e.start(json!({})).await;
    assert_eq!(r.status(), 200, "continued, not created");
    let b: Review = r.json().await.unwrap();
    assert_eq!(b.id, a.id);
    // four days later a new one starts and the old one is abandoned
    e.set_clock(at("2026-12-10T14:00:00Z"));
    let c: Review = ok(e.start(json!({})).await).await;
    assert_ne!(c.id, a.id);
    let old: Review = ok(e
        .get(&format!("/v1/reviews/{}", a.id))
        .send()
        .await
        .unwrap())
    .await;
    assert_eq!(old.status, "abandoned");
    let d: Review = ok(e.start(json!({"fresh": true})).await).await;
    assert_ne!(d.id, c.id);
    let l: ReviewList = ok(e.get("/v1/reviews").send().await.unwrap()).await;
    assert_eq!(l.reviews.len(), 3);
    assert_eq!(l.reviews[0].id, d.id, "newest first");
}

/// weekly-review "Stale open review is closed automatically" (#26).
#[tokio::test]
async fn stale_open_review_is_closed_automatically() {
    let e = open(&yaml(false, true, ""), sunday_17(), None).await;
    let a: Review = ok(e.start(json!({})).await).await;
    // six days later it is still open and offered
    e.set_clock(at("2026-12-12T08:00:00Z"));
    let cur: Review = ok(e.get("/v1/reviews/current").send().await.unwrap()).await;
    assert_eq!(cur.id, a.id);
    // after seven days it is abandoned without anyone starting a new one
    e.set_clock(at("2026-12-14T08:00:00Z"));
    let r = e.get("/v1/reviews/current").send().await.unwrap();
    assert_eq!(r.status(), 404, "no open review is offered");
    let old: Review = ok(e
        .get(&format!("/v1/reviews/{}", a.id))
        .send()
        .await
        .unwrap())
    .await;
    assert_eq!(old.status, "abandoned");
    let l: ReviewList = ok(e.get("/v1/reviews?status=open").send().await.unwrap()).await;
    assert!(l.reviews.is_empty());
}

/// weekly-review "Module or part off".
#[tokio::test]
async fn module_or_part_off_refuses_new_reviews() {
    let e = open(&yaml(false, true, ""), sunday_17(), None).await;
    let r: Review = ok(e.start(json!({})).await).await;
    e.settings(&yaml(
        false,
        false,
        "modules:\n  productivity:\n    enabled: true\n    weekly_review: false\n",
    ));
    assert_eq!(
        error_code(e.start(json!({})).await).await,
        (409, "module_disabled".into())
    );
    assert_eq!(
        error_code(e.accept(&r, "1", json!({})).await).await,
        (409, "module_disabled".into())
    );
    // stored reviews stay readable
    let got: Review = ok(e
        .get(&format!("/v1/reviews/{}", r.id))
        .send()
        .await
        .unwrap())
    .await;
    assert_eq!(got.id, r.id);
    e.settings(&yaml(false, false, ""));
    assert_eq!(
        error_code(e.start(json!({})).await).await,
        (409, "module_disabled".into())
    );
}

/// weekly-review "Goals step".
#[tokio::test]
async fn goals_step_with_progress_and_next_action() {
    let e = open(&yaml(false, true, ""), sunday_17(), None).await;
    let g: Value = ok(e
        .post(
            "/v1/goals",
            json!({"title": "Пробежать полумарафон", "framework": "woop", "target": "2027-05-30",
                   "key_results": [{"title": "Пробежки", "kind": "metric", "start": 0, "target": 40, "unit": "раз"}]}),
        )
        .await)
    .await;
    let gid = g["goal"]["id"].as_str().unwrap().to_string();
    let r: Review = ok(e.start(json!({})).await).await;
    let s = step(&r, "goals");
    assert_eq!(s.entries.len(), 1);
    assert_eq!(s.entries[0].title, "Пробежать полумарафон");
    let detail = s.entries[0].detail.clone().unwrap();
    assert!(detail.contains("нет следующего действия"), "{detail}");
    let p = pid(&r, &gid, "next_action");
    let r: Review = ok(e
        .accept(&r, &p, json!({"title": "Записаться на забег"}))
        .await)
    .await;
    assert_eq!(status_of(&r, &p), "accepted");
    let g: Value = ok(e.get(&format!("/v1/goals/{gid}")).send().await.unwrap()).await;
    let next = g["goal"]["next_action_id"].as_str().unwrap();
    assert_eq!(e.item(next).await.title, "Записаться на забег");
}

async fn next_ready<S, B>(s: &mut S) -> ReviewReady
where
    S: futures::Stream<Item = reqwest::Result<B>> + Unpin,
    B: AsRef<[u8]>,
{
    let mut buf = String::new();
    loop {
        let chunk = tokio::time::timeout(std::time::Duration::from_secs(5), s.next())
            .await
            .expect("no review_ready event")
            .unwrap()
            .unwrap();
        buf.push_str(std::str::from_utf8(chunk.as_ref()).unwrap());
        if let Some(i) = buf.find("event: review_ready\ndata: ") {
            let rest = &buf[i + "event: review_ready\ndata: ".len()..];
            if let Some(end) = rest.find('\n') {
                return serde_json::from_str(&rest[..end]).unwrap();
            }
        }
    }
}

/// weekly-review "Scheduled review" and "Telegram prompt".
#[tokio::test]
async fn scheduled_review_on_sunday_with_a_telegram_prompt() {
    let fake = Arc::new(FakeTelegram::default());
    let e = open(
        &yaml(false, true, "nudges:\n  channels: [app, telegram]\n"),
        at("2026-12-01T05:00:00Z"),
        Some(fake.clone()),
    )
    .await;
    e.seed().await;
    e.daemon.scheduler().tick().await;
    let jobs: JobList = ok(e.get("/v1/scheduler/jobs").send().await.unwrap()).await;
    let job = jobs.jobs.iter().find(|j| j.id == "weekly_review").unwrap();
    assert!(job.active);
    assert_eq!(job.schedule, "weekly sun 18:00 Europe/Moscow");
    assert_eq!(job.next_run.as_deref(), Some("2026-12-06T18:00:00+03:00"));
    let mut sse = e
        .get("/v1/reviews/events")
        .send()
        .await
        .unwrap()
        .bytes_stream();
    // Sunday 09:00:30: the brief (Saturday's goal reminder run was missed)
    e.set_clock(at("2026-12-06T06:00:30Z"));
    let ran = e.daemon.scheduler().tick().await;
    assert_eq!(
        ran,
        [
            ("morning_brief".to_string(), "ran".to_string()),
            ("goal_nudges".to_string(), "skipped_missed".to_string())
        ]
    );
    fake.0.lock().unwrap().clear();
    // Sunday 18:00:20: the review (and the 12:00 goal reminder run, late the same day)
    e.set_clock(at("2026-12-06T15:00:20Z"));
    let ran = e.daemon.scheduler().tick().await;
    assert_eq!(
        ran,
        [
            ("weekly_review".to_string(), "ran".to_string()),
            ("goal_nudges".to_string(), "ran".to_string())
        ]
    );
    assert!(e.daemon.scheduler().tick().await.is_empty(), "once");
    let r: Review = ok(e.get("/v1/reviews/current").send().await.unwrap()).await;
    assert_eq!(r.trigger, "scheduled");
    let ready = next_ready(&mut sse).await;
    assert_eq!(
        (ready.id.as_str(), ready.trigger.as_str()),
        (r.id.as_str(), "scheduled")
    );
    let sent = fake.0.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    assert!(
        sent[0].starts_with("Пора еженедельного обзора."),
        "{}",
        sent[0]
    );
    assert!(
        sent[0].contains("Входящие: 1 · просрочено: 1"),
        "{}",
        sent[0]
    );
    assert!(sent[0].contains("lh review"), "{}", sent[0]);
    let tg = r
        .deliveries
        .iter()
        .find(|d| d.channel == "telegram")
        .unwrap();
    assert_eq!(tg.status, "delivered");
    let job = ok::<JobList>(e.get("/v1/scheduler/jobs").send().await.unwrap())
        .await
        .jobs
        .into_iter()
        .find(|j| j.id == "weekly_review")
        .unwrap();
    assert_eq!(job.next_run.as_deref(), Some("2026-12-13T18:00:00+03:00"));
}

/// weekly-review "Missed scheduled review" and "Part off skips the job".
#[tokio::test]
async fn missed_or_disabled_scheduled_review() {
    let e = open(
        &yaml(
            false,
            false,
            "modules:\n  productivity:\n    enabled: true\n    review_day: fri\n    review_time: \"17:00\"\n",
        ),
        at("2026-12-01T05:00:00Z"),
        None,
    )
    .await;
    e.daemon.scheduler().tick().await;
    // asleep from Friday 16:00 to Saturday 10:00: skipped, no review
    e.set_clock(at("2026-12-05T07:00:00Z"));
    let ran = e.daemon.scheduler().tick().await;
    assert!(
        ran.contains(&("weekly_review".to_string(), "skipped_missed".to_string())),
        "{ran:?}"
    );
    let l: ReviewList = ok(e.get("/v1/reviews").send().await.unwrap()).await;
    assert!(l.reviews.is_empty());
    // the part is off next Friday: skipped_off
    e.settings(&yaml(
        false,
        false,
        "modules:\n  productivity:\n    enabled: true\n    review_day: fri\n    review_time: \"17:00\"\n    weekly_review: false\n",
    ));
    e.set_clock(at("2026-12-11T14:00:10Z"));
    let ran = e.daemon.scheduler().tick().await;
    assert!(
        ran.contains(&("weekly_review".to_string(), "skipped_off".to_string())),
        "{ran:?}"
    );
    // woke at 20:00 the same Friday: a late review
    e.settings(&yaml(
        false,
        false,
        "modules:\n  productivity:\n    enabled: true\n    review_day: fri\n    review_time: \"17:00\"\n",
    ));
    e.set_clock(at("2026-12-18T17:00:00Z"));
    let ran = e.daemon.scheduler().tick().await;
    assert!(
        ran.contains(&("weekly_review".to_string(), "ran".to_string())),
        "{ran:?}"
    );
}
