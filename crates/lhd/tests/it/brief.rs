//! daily-brief scenarios over HTTP with a fixed clock, a scripted model and scripted calendar
//! sources: the brief's facts, model phrasing and the plain fallback, module gate, other
//! dates, storage and events, Telegram delivery, and the scheduler (plan, run, missed runs
//! after sleep, restart, module off, time change, quiet days).

use crate::common;

use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use futures::StreamExt;
use futures::future::BoxFuture;
use lh_calendar::fake::{FakeCalDav, FakeSource};
use lh_calendar::{CalendarInfo, Event, Status, When};
use lh_platform::calendar::{Access, EkAvailability, EkEvent, EkStatus, FakeEventStore};
use lh_platform::secrets::MemoryStore;
use lh_proto::brief::{Brief, BriefList, BriefReady, JobList};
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

/// 2026-12-01 08:00 Europe/Moscow (Tuesday).
fn tuesday_8() -> i64 {
    at("2026-12-01T05:00:00Z")
}

/// Records what it was asked to send.
#[derive(Default)]
struct FakeTelegram(Mutex<Vec<String>>);

impl BriefChannel for FakeTelegram {
    fn send<'a>(&'a self, brief: &'a Brief) -> BoxFuture<'a, Result<(), String>> {
        self.0.lock().unwrap().push(brief.text.clone());
        Box::pin(async { Ok(()) })
    }
}

struct Env {
    home: tempfile::TempDir,
    clock: Arc<AtomicI64>,
    daemon: lhd::Daemon,
    url: String,
    token: String,
    http: reqwest::Client,
    calls: Calls,
    dav: Arc<FakeSource>,
}

fn timed(title: &str, start: &str, end: &str) -> Event {
    Event {
        calendar: WORK.into(),
        uid: format!("{title}@example.com"),
        instance: start.into(),
        title: title.into(),
        location: Some("Офис".into()),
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

async fn open(
    home: tempfile::TempDir,
    clock: Arc<AtomicI64>,
    telegram: Option<Arc<dyn BriefChannel>>,
) -> Env {
    let ek = Arc::new(FakeEventStore::new(
        Access::NotDetermined,
        Access::FullAccess,
    ));
    open_with(home, clock, telegram, ek).await
}

async fn open_with(
    home: tempfile::TempDir,
    clock: Arc<AtomicI64>,
    telegram: Option<Arc<dyn BriefChannel>>,
    ek: Arc<FakeEventStore>,
) -> Env {
    lh_models::init_tls();
    let mut cancelled = timed(
        "Отменённая встреча",
        "2026-12-01T09:00:00Z",
        "2026-12-01T10:00:00Z",
    );
    cancelled.status = Status::Cancelled;
    let dav = Arc::new(FakeSource::new(
        vec![CalendarInfo {
            source_id: WORK.into(),
            name: "Work".into(),
            color: None,
        }],
        vec![
            timed("Планёрка", "2026-12-01T07:00:00Z", "2026-12-01T08:00:00Z"),
            cancelled,
            timed("Стоматолог", "2026-12-03T12:00:00Z", "2026-12-03T13:00:00Z"),
        ],
    ));
    let backends = lhd::calendar::Backends {
        event_store: ek,
        secrets: Arc::new(MemoryStore::new()),
        caldav: Arc::new(FakeCalDav::new(dav.clone(), "app-password")),
        timing: lhd::calendar::Timing::default(),
    };
    let (model, calls) = common::fake_model();
    let c = clock.clone();
    let mut o = lhd::Options::new(home.path().join("data"), home.path().join("config"), model)
        .with_calendar(backends);
    o.clock = Arc::new(move || c.load(Ordering::SeqCst));
    if let Some(t) = telegram {
        o.brief_telegram = Some(t);
    }
    let daemon = lhd::Daemon::open(o).unwrap();
    let l = lhd::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    tokio::spawn(lhd::serve(l, daemon.router(), std::future::pending()));
    Env {
        token: daemon.token().to_string(),
        home,
        clock,
        daemon,
        url,
        http: reqwest::Client::new(),
        calls,
        dav,
    }
}

fn home(settings: &str) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    write_settings(home.path(), settings);
    home
}

fn write_settings(home: &Path, settings: &str) {
    std::fs::create_dir_all(home.join("config")).unwrap();
    std::fs::write(home.join("config/settings.yaml"), settings).unwrap();
}

async fn start(settings: &str, now: i64) -> Env {
    open(home(settings), Arc::new(AtomicI64::new(now)), None).await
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

    async fn task(&self, body: Value) -> TaskItem {
        ok(self.post("/v1/tasks", body).await).await
    }

    async fn briefs(&self) -> Vec<Brief> {
        ok::<BriefList>(self.get("/v1/briefs").send().await.unwrap())
            .await
            .briefs
    }

    async fn jobs(&self) -> JobList {
        ok(self.get("/v1/scheduler/jobs").send().await.unwrap()).await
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

    /// The day's facts: overdue, due today, a plain action, a waiting item to follow up and
    /// a stalled project.
    async fn seed(&self) {
        self.task(json!({"title": "Оплатить счёт", "due": "2026-11-30"}))
            .await;
        self.task(json!({"title": "Отправить отчёт", "due": "2026-12-01T18:00:00+03:00"}))
            .await;
        self.task(
            json!({"title": "Позвонить в банк", "contexts": ["телефон"], "estimate_min": 10}),
        )
        .await;
        self.task(json!({"title": "Прислать смету", "list": "waiting", "waiting_on": "Олег", "due": "2026-11-29"}))
            .await;
        let p: ProjectDetail = ok(self
            .post("/v1/projects", json!({"outcome": "Ремонт на кухне"}))
            .await)
        .await;
        assert_eq!(p.project.status, "active");
    }

    async fn brief_now(&self, body: Value) -> reqwest::Response {
        self.post("/v1/briefs", body).await
    }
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

fn titles(v: &[TaskItem]) -> Vec<&str> {
    v.iter().map(|i| i.title.as_str()).collect()
}

/// daily-brief "Facts computed by code" and "Phrased by the model in the set tone".
#[tokio::test]
async fn brief_from_the_days_facts_phrased_by_the_model() {
    let e = start(
        &yaml(true, true, "nudges:\n  tone: business\n"),
        tuesday_8(),
    )
    .await;
    e.seed().await;
    e.connect_calendar().await;
    let mut sse = e
        .get("/v1/briefs/events")
        .send()
        .await
        .unwrap()
        .bytes_stream();
    let req = e.brief_now(json!({}));
    let answer = async {
        let call = e.calls.next().await;
        let system = call.req.system.clone().unwrap();
        let (_, user) = call.messages().pop().unwrap();
        assert!(system.contains("business"), "{system}");
        assert!(system.contains("never shame"), "{system}");
        assert!(user.contains("10:00–11:00 Планёрка (Офис)"), "{user}");
        assert!(!user.contains("Отменённая"), "{user}");
        assert!(
            user.contains("Оплатить счёт — срок был 30 ноября"),
            "{user}"
        );
        call.answer(&[
            "1 декабря: планёрка 10:00–11:00. ",
            "Просрочен счёт (30 ноября).",
        ]);
    };
    let (r, ()) = tokio::join!(req, answer);
    assert_eq!(r.status(), 201);
    let b: Brief = r.json().await.unwrap();
    assert_eq!((b.source.as_str(), b.tone.as_str()), ("model", "business"));
    assert_eq!(b.model.as_deref(), Some("fake/m"));
    assert_eq!(b.trigger, "manual");
    assert!(b.text.starts_with("1 декабря: планёрка"), "{}", b.text);
    let d = &b.data;
    assert_eq!((d.date.as_str(), d.weekday.as_str()), ("2026-12-01", "tue"));
    assert!(!d.quiet_day);
    assert!(d.calendar.connected && !d.calendar.stale);
    let ev: Vec<&str> = d.calendar.events.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(ev, ["Планёрка"]);
    assert_eq!(titles(&d.overdue), ["Оплатить счёт"]);
    assert_eq!(titles(&d.due_today), ["Отправить отчёт"]);
    assert_eq!(titles(&d.waiting_due), ["Прислать смету"]);
    let s: Vec<&str> = d.suggested.iter().map(|a| a.item.title.as_str()).collect();
    assert_eq!(s, ["Позвонить в банк"]);
    let stalled: Vec<&str> = d
        .stalled_projects
        .iter()
        .map(|p| p.outcome.as_str())
        .collect();
    assert_eq!(stalled, ["Ремонт на кухне"]);
    assert_eq!(b.deliveries.len(), 1);
    assert_eq!(b.deliveries[0].channel, "app");
    // stored and announced
    let today: Brief = ok(e.get("/v1/briefs/today").send().await.unwrap()).await;
    assert_eq!(today.id, b.id);
    let got: Brief = ok(e.get(&format!("/v1/briefs/{}", b.id)).send().await.unwrap()).await;
    assert_eq!(got, b);
    let ready: BriefReady = next_ready(&mut sse).await;
    assert_eq!(
        (ready.id.as_str(), ready.trigger.as_str()),
        (b.id.as_str(), "manual")
    );
}

async fn next_ready<S, B>(s: &mut S) -> BriefReady
where
    S: futures::Stream<Item = reqwest::Result<B>> + Unpin,
    B: AsRef<[u8]>,
{
    let mut buf = String::new();
    tokio::time::timeout(common::WAIT, async {
        loop {
            if let Some(end) = buf.find("\n\n") {
                let block: String = buf.drain(..end + 2).collect();
                if block.contains("event: brief_ready") {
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
    .expect("no brief_ready event")
}

/// daily-brief "Plain text without a model".
#[tokio::test]
async fn plain_text_without_a_model() {
    let e = start(&yaml(false, true, ""), tuesday_8()).await;
    e.seed().await;
    let b: Brief = ok(e.brief_now(json!({})).await).await;
    assert_eq!(b.source, "template");
    assert!(b.fallback.unwrap().contains("no model"));
    assert!(
        b.text.starts_with("Сводка на вторник, 1 декабря."),
        "{}",
        b.text
    );
    assert!(b.text.contains("Календарь не подключён."), "{}", b.text);
    assert!(b.text.contains("Отправить отчёт — до 18:00"), "{}", b.text);
    assert!(
        b.text.contains("Олег: Прислать смету — контроль 29 ноября"),
        "{}",
        b.text
    );
    assert!(
        b.text.contains("1. Позвонить в банк (@телефон, 10 мин)"),
        "{}",
        b.text
    );
    assert!(b.text.contains("• Ремонт на кухне"), "{}", b.text);
    assert!(!e.calls.pending().await);
}

/// daily-brief "Model text with a changed time is not used".
#[tokio::test]
async fn invented_numbers_fall_back_to_the_plain_text() {
    let e = start(&yaml(true, true, ""), tuesday_8()).await;
    e.seed().await;
    let req = e.brief_now(json!({}));
    let answer = async {
        e.calls.next().await.answer(&["Отчёт отправить до 17:30."]);
    };
    let (r, ()) = tokio::join!(req, answer);
    let b: Brief = ok(r).await;
    assert_eq!(b.source, "template");
    assert!(b.model.is_none());
    assert!(b.fallback.unwrap().contains("17"));
    assert!(b.text.contains("Отправить отчёт — до 18:00"));
}

/// daily-brief "Model failure gives the plain text".
#[tokio::test]
async fn model_failure_gives_the_plain_text() {
    let e = start(&yaml(true, true, ""), tuesday_8()).await;
    let req = e.brief_now(json!({}));
    let answer = async {
        e.calls
            .next()
            .await
            .fail(lh_models::ErrorKind::Network, "offline");
    };
    let (r, ()) = tokio::join!(req, answer);
    let b: Brief = ok(r).await;
    assert_eq!(b.source, "template");
    assert!(b.fallback.unwrap().contains("offline"));
    assert!(
        b.text.contains("Дел со сроком на сегодня нет."),
        "{}",
        b.text
    );
}

/// daily-brief "Module off".
#[tokio::test]
async fn module_off_refuses_new_briefs_and_keeps_old_ones() {
    let e = start(&yaml(false, true, ""), tuesday_8()).await;
    let b: Brief = ok(e.brief_now(json!({})).await).await;
    write_settings(e.home.path(), &yaml(false, false, ""));
    // settings are re-read from the file
    let mut off = false;
    for _ in 0..100 {
        let r = e.brief_now(json!({})).await;
        if r.status() == 409 {
            assert_eq!(error_code(r).await, (409, "module_disabled".into()));
            off = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(off, "the module did not turn off");
    let list = e.briefs().await;
    assert!(list.iter().any(|x| x.id == b.id));
}

/// daily-brief "Brief for another date" and "Invalid date".
#[tokio::test]
async fn brief_for_another_date() {
    let e = start(&yaml(false, true, ""), tuesday_8()).await;
    e.seed().await;
    e.connect_calendar().await;
    let b: Brief = ok(e.brief_now(json!({"date": "2026-12-03"})).await).await;
    let d = &b.data;
    assert_eq!((d.date.as_str(), d.weekday.as_str()), ("2026-12-03", "thu"));
    assert_eq!(d.as_of, "2026-12-03T09:00:00+03:00");
    assert_eq!(titles(&d.overdue), ["Оплатить счёт", "Отправить отчёт"]);
    let ev: Vec<&str> = d.calendar.events.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(ev, ["Стоматолог"]);
    assert!(
        b.text.starts_with("Сводка на четверг, 3 декабря."),
        "{}",
        b.text
    );
    let by_date: BriefList = ok(e.get("/v1/briefs?date=2026-12-03").send().await.unwrap()).await;
    assert_eq!(by_date.briefs.len(), 1);
    for bad in ["2026-13-01", "завтра"] {
        assert_eq!(
            error_code(e.brief_now(json!({ "date": bad })).await).await,
            (400, "invalid_request".into())
        );
    }
    assert_eq!(
        error_code(e.get("/v1/briefs/nope").send().await.unwrap()).await,
        (404, "not_found".into())
    );
}

/// daily-brief "Telegram delivery behind a channel".
#[tokio::test]
async fn telegram_channel() {
    let settings = yaml(false, true, "nudges:\n  channels: [app, telegram]\n");
    // the stub fails with a reason and the app still gets the brief
    let e = start(&settings, tuesday_8()).await;
    let b: Brief = ok(e.brief_now(json!({})).await).await;
    let t = b
        .deliveries
        .iter()
        .find(|d| d.channel == "telegram")
        .unwrap();
    assert_eq!(t.status, "failed");
    assert!(t.error.as_deref().unwrap().contains("Telegram"));
    // a working sender gets the text
    let fake = Arc::new(FakeTelegram::default());
    let e = open(
        home(&settings),
        Arc::new(AtomicI64::new(tuesday_8())),
        Some(fake.clone()),
    )
    .await;
    let b: Brief = ok(e.brief_now(json!({})).await).await;
    let t = b
        .deliveries
        .iter()
        .find(|d| d.channel == "telegram")
        .unwrap();
    assert_eq!(t.status, "delivered");
    assert_eq!(*fake.0.lock().unwrap(), vec![b.text.clone()]);
}

/// daily-brief "Scheduled at the brief time".
#[tokio::test]
async fn scheduled_brief_runs_at_the_brief_time() {
    let e = start(&yaml(false, true, ""), tuesday_8()).await;
    assert!(
        e.daemon.scheduler().tick().await.is_empty(),
        "first tick plans"
    );
    let j = e.jobs().await;
    let job = &j.jobs[0];
    assert_eq!(job.id, "morning_brief");
    assert!(job.active);
    assert_eq!(job.schedule, "daily 09:00 Europe/Moscow");
    assert_eq!(job.next_run.as_deref(), Some("2026-12-01T09:00:00+03:00"));
    // 08:59: nothing
    e.set_clock(at("2026-12-01T05:59:00Z"));
    assert!(e.daemon.scheduler().tick().await.is_empty());
    // 09:00:30: runs
    e.set_clock(at("2026-12-01T06:00:30Z"));
    let ran = e.daemon.scheduler().tick().await;
    assert_eq!(ran, [("morning_brief".to_string(), "ran".to_string())]);
    assert!(e.daemon.scheduler().tick().await.is_empty(), "once");
    let list = e.briefs().await;
    assert_eq!(list.len(), 1);
    assert_eq!(
        (list[0].trigger.as_str(), list[0].date.as_str()),
        ("scheduled", "2026-12-01")
    );
    let job = &e.jobs().await.jobs[0];
    assert_eq!(job.next_run.as_deref(), Some("2026-12-02T09:00:00+03:00"));
    assert_eq!(job.last_status.as_deref(), Some("ran"));
}

/// daily-brief "Scheduled brief bypasses the cache".
#[tokio::test]
async fn scheduled_brief_bypasses_the_cache() {
    let e = start(&yaml(false, true, ""), tuesday_8()).await;
    e.connect_calendar().await;
    // a read a minute ago filled the cache
    let manual = e
        .daemon
        .briefs()
        .build(None, "manual", false)
        .await
        .unwrap();
    assert!(!manual.text.contains("Созвон"), "{}", manual.text);
    e.dav.events.lock().unwrap().push(timed(
        "Созвон",
        "2026-12-01T11:00:00Z",
        "2026-12-01T11:30:00Z",
    ));
    e.set_clock(tuesday_8() + 60_000_000);
    let again = e
        .daemon
        .briefs()
        .build(None, "manual", false)
        .await
        .unwrap();
    assert!(
        !again.text.contains("Созвон"),
        "the manual brief uses the cache"
    );
    let queries = e.dav.queries();
    let b = e
        .daemon
        .briefs()
        .build(None, "scheduled", false)
        .await
        .unwrap();
    assert!(b.text.contains("Созвон"), "{}", b.text);
    assert_eq!(e.dav.queries(), queries + 1);
}

/// daily-brief "Missed run after sleep".
#[tokio::test]
async fn missed_runs_after_sleep() {
    let e = start(&yaml(false, true, ""), tuesday_8()).await;
    e.daemon.scheduler().tick().await;
    // asleep until 22:00 the same day: inside quiet hours, skipped (goal reminders at 12:00
    // too)
    e.set_clock(at("2026-12-01T19:00:00Z"));
    assert_eq!(
        e.daemon.scheduler().tick().await,
        [
            ("morning_brief".to_string(), "skipped_missed".to_string()),
            ("goal_nudges".to_string(), "skipped_missed".to_string())
        ]
    );
    assert!(e.briefs().await.is_empty());
    // asleep from Wed 08:00 to Fri 13:00: one late brief for Friday
    e.set_clock(at("2026-12-04T10:00:00Z"));
    assert_eq!(
        e.daemon.scheduler().tick().await,
        [
            ("morning_brief".to_string(), "ran".to_string()),
            ("goal_nudges".to_string(), "ran".to_string())
        ]
    );
    assert!(e.daemon.scheduler().tick().await.is_empty());
    let list = e.briefs().await;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].date, "2026-12-04");
}

/// daily-brief "Jobs survive a restart".
#[tokio::test]
async fn jobs_survive_a_restart() {
    let home = home(&yaml(false, true, ""));
    let clock = Arc::new(AtomicI64::new(tuesday_8()));
    let opts = || {
        let c = clock.clone();
        let (model, _) = common::fake_model();
        let mut o = lhd::Options::new(home.path().join("data"), home.path().join("config"), model);
        o.clock = Arc::new(move || c.load(Ordering::SeqCst));
        o
    };
    let d = lhd::Daemon::open(opts()).unwrap();
    d.scheduler().tick().await;
    d.shutdown().await;
    drop(d);
    // the daemon was stopped over the brief time and starts again at 09:30
    clock.store(at("2026-12-01T06:30:00Z"), Ordering::SeqCst);
    let d = lhd::Daemon::open(opts()).unwrap();
    assert_eq!(
        d.scheduler().tick().await,
        [("morning_brief".to_string(), "ran".to_string())]
    );
    let list = d.briefs().list(None, None).await.unwrap().briefs;
    assert_eq!(list.len(), 1);
}

/// daily-brief "Module off skips the job".
#[tokio::test]
async fn module_off_skips_the_job() {
    let e = start(&yaml(false, false, ""), tuesday_8()).await;
    e.daemon.scheduler().tick().await;
    assert!(!e.jobs().await.jobs[0].active);
    e.set_clock(at("2026-12-01T06:00:00Z"));
    assert_eq!(
        e.daemon.scheduler().tick().await,
        [("morning_brief".to_string(), "skipped_off".to_string())]
    );
    assert!(e.briefs().await.is_empty());
}

/// daily-brief "Brief time from settings" and "Quiet day still gets the brief".
#[tokio::test]
async fn brief_time_change_and_quiet_day() {
    // Saturday 2026-12-05 08:00
    let e = start(
        &yaml(false, true, "    brief_time: \"10:15\"\n"),
        at("2026-12-05T05:00:00Z"),
    )
    .await;
    e.daemon.scheduler().tick().await;
    let job = &e.jobs().await.jobs[0];
    assert_eq!(job.next_run.as_deref(), Some("2026-12-05T10:15:00+03:00"));
    // a time inside the quiet hours moves to their end
    write_settings(
        e.home.path(),
        &yaml(false, true, "    brief_time: \"07:00\"\n"),
    );
    let mut moved = false;
    for _ in 0..100 {
        e.daemon.scheduler().tick().await;
        if e.jobs().await.jobs[0].schedule == "daily 09:00 Europe/Moscow" {
            moved = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(moved, "schedule did not follow the settings");
    let job = &e.jobs().await.jobs[0];
    assert_eq!(job.next_run.as_deref(), Some("2026-12-05T09:00:00+03:00"));
    e.set_clock(at("2026-12-05T06:00:00Z"));
    e.daemon.scheduler().tick().await;
    let b = &e.briefs().await[0];
    assert!(b.data.quiet_day);
    assert!(b.text.contains("тихий день"), "{}", b.text);
}

/// daily-brief "Unreadable calendar is not an empty day" (live bug 2026-12-02: at 09:00 EventKit
/// saw no calendars, answered with no events instead of an error, and the cached empty day gave
/// «событий нет»).
#[tokio::test]
async fn unreadable_calendar_is_not_an_empty_day() {
    let secs = |s: &str| s.parse::<jiff::Timestamp>().unwrap().as_second() as f64;
    let ek = Arc::new(
        FakeEventStore::new(Access::FullAccess, Access::FullAccess)
            .with_calendar("home", "Home")
            .with_event(EkEvent {
                calendar_id: "home".into(),
                uid: "meeting@icloud".into(),
                title: "Встреча".into(),
                location: None,
                start: secs("2026-12-01T10:00:00Z"),
                end: secs("2026-12-01T11:00:00Z"),
                all_day: false,
                tz: Some("Europe/Moscow".into()),
                status: EkStatus::Confirmed,
                availability: EkAvailability::Busy,
                recurring: false,
                attendees: Vec::new(),
            }),
    );
    // 08:41: connected, a manual brief sees the meeting
    let e = open_with(
        home(&yaml(false, true, "")),
        Arc::new(AtomicI64::new(at("2026-12-01T05:41:00Z"))),
        None,
        ek.clone(),
    )
    .await;
    let r = e
        .post("/v1/calendar/accounts", json!({"kind": "eventkit"}))
        .await;
    assert_eq!(r.status(), 201, "{}", r.text().await.unwrap_or_default());
    let b: Brief = ok(e.brief_now(json!({})).await).await;
    assert_eq!(b.data.calendar.events.len(), 1);
    e.daemon.scheduler().tick().await;
    // 09:00: the cache is older than 15 minutes and the store sees no calendars
    ek.set_blind(true);
    e.set_clock(at("2026-12-01T06:00:07Z"));
    let ran = e.daemon.scheduler().tick().await;
    assert_eq!(ran, [("morning_brief".to_string(), "ran".to_string())]);
    let b = &e.briefs().await[0];
    assert_eq!(b.trigger, "scheduled");
    let cal = &b.data.calendar;
    assert!(cal.connected && cal.stale, "{cal:?}");
    let ev: Vec<&str> = cal.events.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(ev, ["Встреча"], "the cached meeting is kept");
    assert!(!b.text.contains("Событий нет"), "{}", b.text);
    assert!(b.text.contains("13:00–14:00 Встреча"), "{}", b.text);
    assert!(b.text.contains("недоступна"), "{}", b.text);
    // nothing cached and nothing readable: «couldn't read», not «no events»
    let b: Brief = ok(e.brief_now(json!({"date": "2026-12-02"})).await).await;
    assert!(b.data.calendar.stale && b.data.calendar.events.is_empty());
    assert!(!b.text.contains("Событий нет"), "{}", b.text);
    assert!(b.text.contains("не удалось прочитать"), "{}", b.text);
    // the store sees its calendars again: a fresh read
    ek.set_blind(false);
    let b: Brief = ok(e.brief_now(json!({})).await).await;
    assert!(!b.data.calendar.stale);
    assert_eq!(b.data.calendar.events.len(), 1);
}
