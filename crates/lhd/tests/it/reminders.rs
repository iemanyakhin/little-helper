//! reminders scenarios over HTTP with a fixed clock, a scripted model and a fake Telegram
//! channel: explicit reminders (module off too), action and follow-up reminders, goal
//! reminders, and the delivery policy (quiet hours, quiet days, daily limit folded into the
//! brief, channels, no repeats), missed reminders after sleep, restarts and DST.

use crate::common;

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use futures::StreamExt;
use futures::future::BoxFuture;
use lh_proto::TaskItem;
use lh_proto::brief::Brief;
use lh_proto::reminders::{GoalNudges, Reminder, ReminderList};
use lhd::brief::BriefChannel;
use lhd::tools::{Tool, ToolCtx};
use serde_json::{Value, json};

use common::Calls;

fn at(iso_utc: &str) -> i64 {
    iso_utc.parse::<jiff::Timestamp>().unwrap().as_microsecond()
}

/// Tuesday 2026-12-01 09:00 Europe/Moscow.
fn tuesday_9() -> i64 {
    at("2026-12-01T06:00:00Z")
}

fn yaml(on: bool, extra: &str) -> String {
    let mut s = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\n".to_string();
    if on {
        s.push_str("modules:\n  productivity:\n    enabled: true\n");
    }
    s.push_str(extra);
    s
}

const TG: &str = "nudges:\n  channels: [app, telegram]\n";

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
    home: tempfile::TempDir,
    clock: Arc<AtomicI64>,
    daemon: lhd::Daemon,
    url: String,
    token: String,
    http: reqwest::Client,
    calls: Calls,
    tg: Arc<FakeTelegram>,
}

async fn open_in(home: tempfile::TempDir, clock: Arc<AtomicI64>) -> Env {
    lh_models::init_tls();
    let (model, calls) = common::fake_model();
    let tg = Arc::new(FakeTelegram::default());
    let c = clock.clone();
    let mut o = lhd::Options::new(home.path().join("data"), home.path().join("config"), model);
    o.clock = Arc::new(move || c.load(Ordering::SeqCst));
    o.brief_telegram = Some(tg.clone());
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
        tg,
    }
}

async fn start(settings: &str, now: i64) -> Env {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::fs::write(home.path().join("config/settings.yaml"), settings).unwrap();
    open_in(home, Arc::new(AtomicI64::new(now))).await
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
        std::fs::write(self.home.path().join("config/settings.yaml"), s).unwrap();
    }

    async fn remind(&self, body: Value) -> Reminder {
        let r = self.post("/v1/reminders", body).await;
        assert_eq!(r.status(), 201, "{}", r.text().await.unwrap_or_default());
        r.json().await.unwrap()
    }

    async fn get_reminder(&self, id: &str) -> Reminder {
        ok(self
            .get(&format!("/v1/reminders/{id}"))
            .send()
            .await
            .unwrap())
        .await
    }

    async fn all(&self) -> Vec<Reminder> {
        ok::<ReminderList>(self.get("/v1/reminders").send().await.unwrap())
            .await
            .reminders
    }

    async fn task(&self, body: Value) -> TaskItem {
        ok(self.post("/v1/tasks", body).await).await
    }

    /// Tick the scheduler (jobs, then reminders).
    async fn tick(&self) {
        self.daemon.scheduler().tick().await;
    }

    /// Reminder texts sent to Telegram since the last call (briefs are left out).
    fn sent(&self) -> Vec<String> {
        std::mem::take(&mut *self.tg.0.lock().unwrap())
            .into_iter()
            .filter(|t| t.starts_with("Напоминание"))
            .collect()
    }

    async fn by_status(&self, status: &str) -> Vec<Reminder> {
        self.all()
            .await
            .into_iter()
            .filter(|r| r.status == status)
            .collect()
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

async fn next_reminder<S, B>(s: &mut S) -> Reminder
where
    S: futures::Stream<Item = reqwest::Result<B>> + Unpin,
    B: AsRef<[u8]>,
{
    let mut buf = String::new();
    loop {
        let chunk = tokio::time::timeout(std::time::Duration::from_secs(5), s.next())
            .await
            .expect("no reminder event")
            .unwrap()
            .unwrap();
        buf.push_str(std::str::from_utf8(chunk.as_ref()).unwrap());
        if let Some(i) = buf.find("event: reminder\ndata: ") {
            let rest = &buf[i + "event: reminder\ndata: ".len()..];
            if let Some(end) = rest.find('\n') {
                return serde_json::from_str(&rest[..end]).unwrap();
            }
        }
    }
}

/// reminders "Explicit reminder by a phrase" (module off) and "Delivered once to the app and
/// Telegram".
#[tokio::test]
async fn explicit_reminder_by_a_phrase_with_the_module_off() {
    let e = start(&yaml(false, TG), tuesday_9()).await;
    let r = e
        .remind(json!({"text": "напомни завтра в 10 позвонить Олегу"}))
        .await;
    assert_eq!(
        (
            r.kind.as_str(),
            r.text.as_str(),
            r.due.as_str(),
            r.status.as_str()
        ),
        (
            "explicit",
            "позвонить Олегу",
            "2026-12-02T10:00:00+03:00",
            "scheduled"
        )
    );
    assert_eq!(r.when_text.as_deref(), Some("завтра в 10"));
    let mut sse = e
        .get("/v1/reminders/events")
        .send()
        .await
        .unwrap()
        .bytes_stream();
    e.set_clock(at("2026-12-02T06:59:00Z"));
    e.tick().await;
    assert_eq!(e.get_reminder(&r.id).await.status, "scheduled");
    e.set_clock(at("2026-12-02T07:00:10Z"));
    e.tick().await;
    let got = e.get_reminder(&r.id).await;
    assert_eq!(got.status, "delivered");
    assert!(!got.late);
    let chans: Vec<(&str, &str)> = got
        .deliveries
        .iter()
        .map(|d| (d.channel.as_str(), d.status.as_str()))
        .collect();
    assert_eq!(chans, [("app", "delivered"), ("telegram", "delivered")]);
    assert_eq!(e.sent(), ["Напоминание: позвонить Олегу"]);
    assert_eq!(next_reminder(&mut sse).await.id, r.id);
    // never twice
    e.set_clock(at("2026-12-02T07:01:00Z"));
    e.tick().await;
    assert!(e.sent().is_empty());
    // with an explicit `when`
    let r = e
        .remind(json!({"text": "Купить хлеб", "when": "2026-12-03T18:30"}))
        .await;
    assert_eq!(r.due, "2026-12-03T18:30:00+03:00");
}

/// reminders "Explicit reminder needs a time in the future".
#[tokio::test]
async fn explicit_reminder_errors_and_cancel() {
    let e = start(&yaml(false, ""), tuesday_9()).await;
    for body in [
        json!({"text": "позвонить Олегу"}),
        json!({"text": "позвонить Олегу", "when": "вчера в 10"}),
        json!({"text": "", "when": "завтра в 10"}),
    ] {
        assert_eq!(
            error_code(e.post("/v1/reminders", body).await).await,
            (400, "invalid_request".into())
        );
    }
    let r = e
        .remind(json!({"text": "позвонить Олегу", "when": "завтра в 10"}))
        .await;
    let del = |id: String| {
        let http = e.http.clone();
        let url = format!("{}/v1/reminders/{id}", e.url);
        let token = e.token.clone();
        async move { http.delete(url).bearer_auth(token).send().await.unwrap() }
    };
    let c: Reminder = ok(del(r.id.clone()).await).await;
    assert_eq!(
        (c.status.as_str(), c.reason.as_deref()),
        ("cancelled", Some("user"))
    );
    assert_eq!(
        error_code(del(r.id.clone()).await).await,
        (409, "conflict".into())
    );
    e.set_clock(at("2026-12-02T07:00:10Z"));
    e.tick().await;
    assert_eq!(e.get_reminder(&r.id).await.status, "cancelled");
    assert!(e.sent().is_empty());
}

/// reminders "Quiet hours hold reminders until their end" and "Missed reminder is delivered
/// once, late".
#[tokio::test]
async fn quiet_hours_and_missed_reminders() {
    let e = start(&yaml(false, TG), tuesday_9()).await;
    let evening = e
        .remind(json!({"text": "полить цветы", "when": "сегодня в 20:00"}))
        .await;
    let night = e
        .remind(json!({"text": "принять таблетку", "when": "сегодня в 22:30"}))
        .await;
    // asleep from 19:00 to 22:31: the 20:00 one is late and inside the quiet hours: held
    e.set_clock(at("2026-12-01T19:31:00Z"));
    e.tick().await;
    let h = e.get_reminder(&evening.id).await;
    assert_eq!(
        (
            h.status.as_str(),
            h.reason.as_deref(),
            h.held_until.as_deref()
        ),
        (
            "held",
            Some("quiet_hours"),
            Some("2026-12-02T09:00:00+03:00")
        )
    );
    // the 22:30 one was set inside the quiet hours on purpose and is on time: delivered
    assert_eq!(e.get_reminder(&night.id).await.status, "delivered");
    assert_eq!(e.sent(), ["Напоминание: принять таблетку"]);
    // 09:00 next morning: the held one goes out once, marked late
    e.set_clock(at("2026-12-02T06:00:05Z"));
    e.tick().await;
    let d = e.get_reminder(&evening.id).await;
    assert_eq!(d.status, "delivered");
    assert!(d.late);
    assert_eq!(
        e.sent(),
        ["Напоминание (было на 1 декабря 20:00): полить цветы"]
    );
    e.tick().await;
    assert!(e.sent().is_empty(), "once");
}

/// reminders "Reminders survive a restart".
#[tokio::test]
async fn reminders_survive_a_restart() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::fs::write(home.path().join("config/settings.yaml"), yaml(false, "")).unwrap();
    let clock = Arc::new(AtomicI64::new(tuesday_9()));
    let opts = || {
        let c = clock.clone();
        let (model, _) = common::fake_model();
        let mut o = lhd::Options::new(home.path().join("data"), home.path().join("config"), model);
        o.clock = Arc::new(move || c.load(Ordering::SeqCst));
        o
    };
    let d = lhd::Daemon::open(opts()).unwrap();
    let r = d
        .reminders()
        .add(lh_proto::reminders::NewReminder {
            text: "позвонить Олегу".into(),
            when: Some("сегодня в 15:00".into()),
        })
        .await
        .unwrap();
    d.shutdown().await;
    drop(d);
    // the daemon was stopped over 15:00 and starts at 16:00
    clock.store(at("2026-12-01T13:00:00Z"), Ordering::SeqCst);
    let d = lhd::Daemon::open(opts()).unwrap();
    d.scheduler().tick().await;
    let got = d.reminders().get(&r.id).await.unwrap();
    assert_eq!(got.status, "delivered");
    assert!(got.late);
    d.scheduler().tick().await;
    let all = d.reminders().list(None, None).await.unwrap().reminders;
    assert_eq!(all.len(), 1, "no duplicate after the restart");
}

/// reminders "Explicit reminder across a DST change".
#[tokio::test]
async fn explicit_reminder_across_a_dst_change() {
    let s = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Berlin\n";
    // Saturday 2026-03-28 12:00 CET; clocks go forward that night
    let e = start(s, at("2026-03-28T11:00:00Z")).await;
    let r = e
        .remind(json!({"text": "позвонить маме", "when": "завтра в 10"}))
        .await;
    assert_eq!(r.due, "2026-03-29T10:00:00+02:00");
    e.set_clock(at("2026-03-29T07:59:00Z"));
    e.tick().await;
    assert_eq!(e.get_reminder(&r.id).await.status, "scheduled");
    e.set_clock(at("2026-03-29T08:00:05Z"));
    e.tick().await;
    assert_eq!(e.get_reminder(&r.id).await.status, "delivered");
}

/// reminders "Action reminders at the time or before".
#[tokio::test]
async fn action_reminders_at_the_time_and_before() {
    let e = start(&yaml(true, TG), tuesday_9()).await;
    let a = e
        .task(json!({"title": "Созвон с банком", "due": "2026-12-01T15:00:00+03:00"}))
        .await;
    e.task(json!({"title": "Купить подарок", "due": "2026-12-01"}))
        .await;
    e.tick().await;
    let planned = e.by_status("scheduled").await;
    assert_eq!(
        planned.len(),
        1,
        "date-only actions are in the brief, not reminders"
    );
    assert_eq!(planned[0].source_id.as_deref(), Some(a.id.as_str()));
    assert_eq!(planned[0].due, "2026-12-01T15:00:00+03:00");
    e.set_clock(at("2026-12-01T12:00:10Z"));
    e.tick().await;
    assert_eq!(e.sent(), ["Напоминание: Пора: Созвон с банком"]);
    e.tick().await;
    assert!(e.sent().is_empty(), "deduplicated");
    // 30 minutes before, for a new action
    e.settings(&yaml(
        true,
        "nudges:\n  channels: [app, telegram]\n  action_reminders: before\n  action_lead_min: 30\n",
    ));
    e.task(json!({"title": "Встреча с Олегом", "due": "2026-12-01T17:00:00+03:00"}))
        .await;
    e.set_clock(at("2026-12-01T13:29:00Z"));
    e.tick().await;
    assert!(e.sent().is_empty());
    e.set_clock(at("2026-12-01T13:30:05Z"));
    e.tick().await;
    assert_eq!(e.sent(), ["Напоминание: Через 30 мин: Встреча с Олегом"]);
}

/// reminders "Changed or done items are not reminded".
#[tokio::test]
async fn changed_or_done_items_are_not_reminded() {
    let e = start(&yaml(true, ""), tuesday_9()).await;
    let a = e
        .task(json!({"title": "Созвон", "due": "2026-12-01T15:00:00+03:00"}))
        .await;
    let b = e
        .task(json!({"title": "Отчёт", "due": "2026-12-01T16:00:00+03:00"}))
        .await;
    e.tick().await;
    let r: Value = ok(e
        .post(&format!("/v1/tasks/{}/complete", a.id), json!({}))
        .await)
    .await;
    assert_eq!(r["item"]["status"], "done");
    let r = e
        .http
        .patch(format!("{}/v1/tasks/{}", e.url, b.id))
        .bearer_auth(&e.token)
        .json(&json!({"due": "2026-12-01T17:00:00+03:00"}))
        .send()
        .await
        .unwrap();
    assert!(r.status().is_success());
    e.set_clock(at("2026-12-01T14:00:10Z"));
    e.tick().await;
    let all = e.all().await;
    let st = |src: &str, due: &str| {
        all.iter()
            .find(|r| r.source_id.as_deref() == Some(src) && r.due == due)
            .map(|r| (r.status.clone(), r.reason.clone()))
            .unwrap()
    };
    assert_eq!(
        st(&a.id, "2026-12-01T15:00:00+03:00"),
        ("cancelled".into(), Some("changed".into()))
    );
    assert_eq!(
        st(&b.id, "2026-12-01T16:00:00+03:00"),
        ("cancelled".into(), Some("changed".into()))
    );
    assert_eq!(st(&b.id, "2026-12-01T17:00:00+03:00").0, "delivered");
}

/// reminders "Waiting follow-up".
#[tokio::test]
async fn waiting_follow_up_reminder() {
    let e = start(&yaml(true, TG), tuesday_9()).await;
    e.task(json!({"title": "Прислать смету", "list": "waiting", "waiting_on": "Олег", "due": "2026-12-01T11:00:00+03:00"}))
        .await;
    e.set_clock(at("2026-12-01T08:00:10Z"));
    e.tick().await;
    assert_eq!(
        e.sent(),
        ["Напоминание: Пора напомнить (Олег): Прислать смету"]
    );
}

/// reminders "Daily limit folds the rest into the brief" and "Explicit reminders ignore the
/// limit and quiet days".
#[tokio::test]
async fn daily_limit_folds_into_the_next_brief() {
    let e = start(&yaml(true, TG), tuesday_9()).await;
    for t in ["Первое", "Второе", "Третье", "Четвёртое"] {
        e.task(json!({"title": t, "due": "2026-12-01T15:00:00+03:00"}))
            .await;
    }
    let x = e
        .remind(json!({"text": "позвонить Олегу", "when": "сегодня в 15:00"}))
        .await;
    e.set_clock(at("2026-12-01T12:00:10Z"));
    e.tick().await;
    assert_eq!(e.get_reminder(&x.id).await.status, "delivered");
    let folded = e.by_status("folded").await;
    assert_eq!(folded.len(), 1);
    assert_eq!(folded[0].reason.as_deref(), Some("daily_limit"));
    assert_eq!(
        e.by_status("delivered").await.len(),
        4,
        "3 nudges + 1 explicit"
    );
    assert_eq!(e.sent().len(), 4);
    // the next brief lists it, and it is not shown twice
    e.set_clock(at("2026-12-02T06:00:30Z"));
    let b: Brief = ok(e.post("/v1/briefs", json!({})).await).await;
    assert_eq!(b.data.reminders.len(), 1);
    assert!(b.text.contains("Напоминания:"), "{}", b.text);
    assert!(b.text.contains(&folded[0].text), "{}", b.text);
    assert_eq!(e.get_reminder(&folded[0].id).await.status, "briefed");
    let b: Brief = ok(e.post("/v1/briefs", json!({})).await).await;
    assert!(b.data.reminders.is_empty());
}

/// reminders "Weekends are brief-only".
#[tokio::test]
async fn weekends_are_brief_only_for_nudges() {
    // Saturday 2026-12-05 09:00
    let e = start(&yaml(true, TG), at("2026-12-05T06:00:00Z")).await;
    let a = e
        .task(json!({"title": "Купить краску", "due": "2026-12-05T12:00:00+03:00"}))
        .await;
    let x = e
        .remind(json!({"text": "забрать посылку", "when": "сегодня в 12:00"}))
        .await;
    e.set_clock(at("2026-12-05T09:00:10Z"));
    e.tick().await;
    assert_eq!(e.get_reminder(&x.id).await.status, "delivered");
    let r = e
        .all()
        .await
        .into_iter()
        .find(|r| r.source_id.as_deref() == Some(a.id.as_str()))
        .unwrap();
    assert_eq!(
        (r.status.as_str(), r.reason.as_deref()),
        ("folded", Some("quiet_day"))
    );
    assert_eq!(e.sent(), ["Напоминание: забрать посылку"]);
}

/// reminders "Module-gated reminders stop with the module".
#[tokio::test]
async fn module_off_stops_nudges_but_not_explicit_reminders() {
    let e = start(&yaml(true, ""), tuesday_9()).await;
    e.task(json!({"title": "Созвон", "due": "2026-12-01T15:00:00+03:00"}))
        .await;
    let x = e
        .remind(json!({"text": "позвонить Олегу", "when": "сегодня в 15:00"}))
        .await;
    e.tick().await;
    e.settings(&yaml(false, ""));
    e.set_clock(at("2026-12-01T12:00:10Z"));
    e.tick().await;
    assert_eq!(e.get_reminder(&x.id).await.status, "delivered");
    let action = e
        .all()
        .await
        .into_iter()
        .find(|r| r.kind == "action")
        .unwrap();
    assert_eq!(
        (action.status.as_str(), action.reason.as_deref()),
        ("cancelled", Some("module_off"))
    );
}

async fn stalled_goal(e: &Env) -> String {
    let g: Value = ok(e
        .post(
            "/v1/goals",
            json!({"title": "Полумарафон", "framework": "woop", "target": "2027-05-30"}),
        )
        .await)
    .await;
    g["goal"]["id"].as_str().unwrap().to_string()
}

/// reminders "Goal reminders by frequency" and "Per-goal override".
#[tokio::test]
async fn goal_reminders_follow_the_frequency_and_overrides() {
    let e = start(
        &yaml(
            true,
            "nudges:\n  channels: [app, telegram]\n  stalled_frequency: daily\n",
        ),
        tuesday_9(),
    )
    .await;
    let gid = stalled_goal(&e).await;
    // nine days later at 12:00:10 (Thursday): the job plans one reminder, delivered at once
    e.set_clock(at("2026-12-10T08:00:00Z"));
    e.tick().await;
    e.set_clock(at("2026-12-10T09:00:10Z"));
    e.tick().await;
    let sent = e.sent();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(
        sent[0].contains("По цели «Полумарафон» 9 дн. без отметок"),
        "{}",
        sent[0]
    );
    // daily: again on Friday
    e.set_clock(at("2026-12-11T09:00:10Z"));
    e.tick().await;
    assert_eq!(e.sent().len(), 1);
    // the goal's own frequency: weekly → nothing on Monday (3 days later)
    let r = e
        .http
        .put(format!("{}/v1/goals/{gid}/nudges", e.url))
        .bearer_auth(&e.token)
        .json(&json!({"frequency": "weekly", "tone": "coach"}))
        .send()
        .await
        .unwrap();
    let g: GoalNudges = ok(r).await;
    assert_eq!(g.frequency.as_deref(), Some("weekly"));
    e.set_clock(at("2026-12-14T09:00:10Z"));
    e.tick().await;
    assert!(e.sent().is_empty());
    // a week after the last one it comes again
    e.set_clock(at("2026-12-18T09:00:10Z"));
    e.tick().await;
    assert_eq!(e.sent().len(), 1);
    // bad override values are refused
    let r = e
        .http
        .put(format!("{}/v1/goals/{gid}/nudges", e.url))
        .bearer_auth(&e.token)
        .json(&json!({"frequency": "hourly"}))
        .send()
        .await
        .unwrap();
    assert_eq!(error_code(r).await, (400, "invalid_request".into()));
    let got: GoalNudges = ok(e
        .get(&format!("/v1/goals/{gid}/nudges"))
        .send()
        .await
        .unwrap())
    .await;
    assert_eq!(got.tone.as_deref(), Some("coach"));
}

/// reminders "Goal reminders only in the review by default" and "Goal reminder phrased in the
/// tone".
#[tokio::test]
async fn goal_reminder_default_and_phrasing() {
    let e = start(&yaml(true, ""), tuesday_9()).await;
    stalled_goal(&e).await;
    e.set_clock(at("2026-12-10T08:00:00Z"));
    e.tick().await;
    e.set_clock(at("2026-12-10T09:00:10Z"));
    e.tick().await;
    assert!(
        e.all().await.iter().all(|r| r.kind != "goal"),
        "review_only: no goal reminders"
    );
    e.settings(&yaml(
        true,
        "default_model: fake/m\nnudges:\n  tone: business\n  stalled_frequency: weekly\n",
    ));
    e.set_clock(at("2026-12-11T09:00:10Z"));
    let tick = e.tick();
    // the late morning brief asks the model first; the goal reminder after it
    let answer = async {
        loop {
            let call = e.calls.next().await;
            let system = call.req.system.clone().unwrap();
            if system.contains("reminder about a goal") {
                assert!(system.contains("business"), "{system}");
                assert!(system.contains("never shame"), "{system}");
                call.answer(&["«Полумарафон»: 10 дн. без отметок. Что дальше?"]);
                break;
            }
            call.answer(&[""]);
        }
    };
    tokio::join!(tick, answer);
    let g = e
        .all()
        .await
        .into_iter()
        .find(|r| r.kind == "goal")
        .unwrap();
    assert_eq!(g.text, "«Полумарафон»: 10 дн. без отметок. Что дальше?");
    assert_eq!(g.status, "delivered");
}

/// reminders "Reminder tool shows the computed moment".
#[tokio::test]
async fn reminder_tool_approval_and_call() {
    let e = start(&yaml(false, ""), tuesday_9()).await;
    let tool = lhd::tools::reminders::ReminderAdd(e.daemon.reminders().clone());
    let args = json!({"text": "позвонить Олегу", "when": "завтра в 10"});
    let card = tool.prepare(&args).unwrap().unwrap();
    assert_eq!(
        card,
        "Напомнить: позвонить Олегу\nКогда: 2 декабря 10:00 («завтра в 10»)"
    );
    let late = tool
        .prepare(&json!({"text": "x", "when": "сегодня в 23:00"}))
        .unwrap()
        .unwrap();
    assert!(late.contains("тихие часы"), "{late}");
    assert!(
        tool.prepare(&json!({"text": "x", "when": "вчера"}))
            .is_err()
    );
    let out = tool.call(args, &ToolCtx::default()).await.unwrap();
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["due"], "2026-12-02T10:00:00+03:00");
    assert_eq!(e.all().await.len(), 1);
}
