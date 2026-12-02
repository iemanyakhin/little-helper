//! calendar-read scenarios over HTTP with scripted sources (no EventKit, no network): EventKit
//! connect and permissions, CalDAV accounts and secrets, the cache, free/busy, ranges, ordering
//! and the `calendar_events` tool.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use jiff::Timestamp;
use jiff::civil::date;
use lh_calendar::fake::{FakeCalDav, FakeSource};
use lh_calendar::{CalendarInfo, Event, Status, Transparency, When};
use lh_platform::calendar::{Access, EkAvailability, EkEvent, EkStatus, FakeEventStore};
use lh_platform::secrets::{MemoryStore, SecretStore};
use lh_proto::calendar::{
    CalendarAccountList, CalendarEvents, CalendarList, ConnectedAccount, FreeBusy,
};
use serde_json::{Value, json};

use common::{Harness, is_end};

const M: &str = "fake/m";
const SETTINGS: &str = "memory:\n  engine: sqlite\ntime:\n  tz: Europe/Moscow\n";
const WORK: &str = "https://dav.example.com/home/work/";

fn ts(s: &str) -> Timestamp {
    s.parse().unwrap()
}

/// 2026-12-01T12:00 Europe/Moscow.
fn now_us() -> i64 {
    ts("2026-12-01T09:00:00Z").as_microsecond()
}

struct Env {
    h: Harness,
    clock: Arc<AtomicI64>,
    ek: Arc<FakeEventStore>,
    secrets: Arc<MemoryStore>,
    dav: Arc<FakeSource>,
    factory: Arc<FakeCalDav>,
}

fn timed(title: &str, start: &str, end: &str) -> Event {
    Event {
        calendar: WORK.into(),
        uid: format!("{title}@example.com"),
        instance: start.into(),
        title: title.into(),
        location: None,
        when: When::Timed {
            start: ts(start),
            end: ts(end),
        },
        tz: Some("Europe/Moscow".into()),
        status: Status::Confirmed,
        transparency: None,
        recurring: false,
    }
}

fn dav_events() -> Vec<Event> {
    let mut free = timed(
        "Обед (свободен)",
        "2026-12-02T10:00:00Z",
        "2026-12-02T11:00:00Z",
    );
    free.transparency = Some(Transparency::Free);
    let mut cancelled = timed("Отменено", "2026-12-02T12:00:00Z", "2026-12-02T13:00:00Z");
    cancelled.status = Status::Cancelled;
    let mut all_day = timed(
        "День рождения Олега",
        "2026-12-02T00:00:00Z",
        "2026-12-02T00:00:00Z",
    );
    all_day.when = When::AllDay {
        start: date(2026, 12, 2),
        end: date(2026, 12, 3),
    };
    vec![
        // 10:00–11:00 and 10:30–12:00 Moscow
        timed("Стоматолог", "2026-12-02T07:00:00Z", "2026-12-02T08:00:00Z"),
        timed("Созвон", "2026-12-02T07:30:00Z", "2026-12-02T09:00:00Z"),
        free,
        cancelled,
        all_day,
    ]
}

async fn env_with(ek: FakeEventStore) -> Env {
    let clock = Arc::new(AtomicI64::new(now_us()));
    let c = clock.clone();
    let ek = Arc::new(ek);
    let secrets = Arc::new(MemoryStore::new());
    let dav = Arc::new(FakeSource::new(
        vec![CalendarInfo {
            source_id: WORK.into(),
            name: "Work".into(),
            color: Some("#FF0000FF".into()),
        }],
        dav_events(),
    ));
    let factory = Arc::new(FakeCalDav::new(dav.clone(), "app-password"));
    let backends = lhd::calendar::Backends {
        event_store: ek.clone(),
        secrets: secrets.clone(),
        caldav: factory.clone(),
    };
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("config")).unwrap();
    std::fs::write(home.path().join("config/settings.yaml"), SETTINGS).unwrap();
    let (model, calls) = common::fake_model();
    let h = common::start_opts(home, common::test_tools, model, calls, move |mut o| {
        o.clock = Arc::new(move || c.load(Ordering::SeqCst));
        o.with_calendar(backends)
    })
    .await;
    Env {
        h,
        clock,
        ek,
        secrets,
        dav,
        factory,
    }
}

async fn env() -> Env {
    env_with(FakeEventStore::new(
        Access::NotDetermined,
        Access::FullAccess,
    ))
    .await
}

async fn error_code(r: reqwest::Response) -> (u16, String, String) {
    let s = r.status().as_u16();
    let e: lh_proto::ApiError = r.json().await.unwrap();
    (s, e.error.code, e.error.message)
}

async fn connect(h: &Harness, body: Value) -> reqwest::Response {
    h.post("/v1/calendar/accounts")
        .json(&body)
        .send()
        .await
        .unwrap()
}

async fn connect_dav(h: &Harness) -> ConnectedAccount {
    let r = connect(
        h,
        json!({"kind": "caldav", "url": "https://dav.example.com/", "username": "me", "password": "app-password"}),
    )
    .await;
    assert_eq!(r.status(), 201, "{}", r.text().await.unwrap_or_default());
    r.json().await.unwrap()
}

async fn events(h: &Harness, query: &str) -> CalendarEvents {
    let r = h
        .get(&format!("/v1/calendar/events{query}"))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap_or_default());
    r.json().await.unwrap()
}

fn ek_event(title: &str, start: &str, end: &str) -> EkEvent {
    EkEvent {
        calendar_id: "ek-home".into(),
        uid: format!("{title}@icloud"),
        title: title.into(),
        location: Some("Клиника".into()),
        start: ts(start).as_second() as f64,
        end: ts(end).as_second() as f64,
        all_day: false,
        tz: Some("Europe/Moscow".into()),
        status: EkStatus::Confirmed,
        availability: EkAvailability::Busy,
        recurring: false,
    }
}

/// calendar-read "Connect asks once".
#[tokio::test]
async fn connect_asks_once() {
    let e = env_with(
        FakeEventStore::new(Access::NotDetermined, Access::FullAccess)
            .with_calendar("ek-home", "Home")
            .with_event(ek_event(
                "Стоматолог",
                "2026-12-02T07:00:00Z",
                "2026-12-02T08:00:00Z",
            )),
    )
    .await;
    let r = connect(&e.h, json!({"kind": "eventkit"})).await;
    assert_eq!(r.status(), 201);
    let a: ConnectedAccount = r.json().await.unwrap();
    assert_eq!(a.account.kind, "eventkit");
    assert_eq!(a.calendars.len(), 1);
    assert_eq!(a.calendars[0].name, "Home (iCloud)");
    assert_eq!(e.ek.requests(), 1);
    // a second connect is refused and does not ask again
    let (s, code, _) = error_code(connect(&e.h, json!({"kind": "eventkit"})).await).await;
    assert_eq!((s, code.as_str()), (409, "already_connected"));
    assert_eq!(e.ek.requests(), 1);
    let v = events(&e.h, "?from=2026-12-02").await;
    assert_eq!(v.events.len(), 1);
    assert_eq!(v.events[0].start, "2026-12-02T10:00:00+03:00");
    assert_eq!(v.events[0].calendar, "Home (iCloud)");
    assert_eq!(e.ek.requests(), 1);
}

/// calendar-read "Denied access".
#[tokio::test]
async fn denied_access() {
    let e = env_with(FakeEventStore::new(Access::Denied, Access::FullAccess)).await;
    let (s, code, msg) = error_code(connect(&e.h, json!({"kind": "eventkit"})).await).await;
    assert_eq!((s, code.as_str()), (403, "permission_denied"));
    assert!(msg.contains("Privacy & Security"), "{msg}");
    assert_eq!(e.ek.requests(), 0);
    let l: CalendarAccountList =
        e.h.get("/v1/calendar/accounts")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
    assert!(l.accounts.is_empty());
}

/// The user declines the dialog.
#[tokio::test]
async fn declined_dialog() {
    let e = env_with(FakeEventStore::new(Access::NotDetermined, Access::Denied)).await;
    let (s, code, _) = error_code(connect(&e.h, json!({"kind": "eventkit"})).await).await;
    assert_eq!((s, code.as_str()), (403, "permission_denied"));
    assert_eq!(e.ek.requests(), 1);
}

/// calendar-read "Reading never asks".
#[tokio::test]
async fn reading_never_asks() {
    let e = env_with(
        FakeEventStore::new(Access::FullAccess, Access::FullAccess)
            .with_calendar("ek-home", "Home"),
    )
    .await;
    assert_eq!(
        connect(&e.h, json!({"kind": "eventkit"})).await.status(),
        201
    );
    e.ek.set_status(Access::Denied);
    let v = events(&e.h, "?from=2026-12-02").await;
    assert!(v.stale);
    assert_eq!(v.issues[0].code, "permission_denied");
    let r = e.h.post("/v1/calendar/sync").send().await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(e.ek.requests(), 0);
}

/// calendar-read "Store that sees no calendars".
#[tokio::test]
async fn store_that_sees_no_calendars() {
    let e = env_with(
        FakeEventStore::new(Access::FullAccess, Access::FullAccess)
            .with_calendar("ek-home", "Home")
            .with_event(EkEvent {
                calendar_id: "ek-home".into(),
                uid: "gym@icloud".into(),
                title: "Спортзал".into(),
                location: None,
                start: ts("2026-12-02T15:00:00Z").as_second() as f64,
                end: ts("2026-12-02T16:00:00Z").as_second() as f64,
                all_day: false,
                tz: Some("Europe/Moscow".into()),
                status: EkStatus::Confirmed,
                availability: EkAvailability::Busy,
                recurring: false,
            }),
    )
    .await;
    assert_eq!(
        connect(&e.h, json!({"kind": "eventkit"})).await.status(),
        201
    );
    let v = events(&e.h, "?from=2026-12-02").await;
    assert_eq!(v.events.len(), 1);
    assert!(!v.stale);
    e.clock
        .store(now_us() + 16 * 60 * 1_000_000, Ordering::SeqCst);
    e.ek.set_blind(true);
    let v = events(&e.h, "?from=2026-12-02").await;
    assert!(v.stale);
    assert_eq!(v.issues[0].code, "unavailable");
    let t: Vec<&str> = v.events.iter().map(|x| x.title.as_str()).collect();
    assert_eq!(t, ["Спортзал"]);
}

/// calendar-read "Not on Linux".
#[tokio::test]
async fn not_on_linux() {
    let home = tempfile::tempdir().unwrap();
    let (model, calls) = common::fake_model();
    // Options::new defaults to the offline backends: no EventKit.
    let h = common::start_opts(home, common::test_tools, model, calls, |o| o).await;
    let (s, code, _) = error_code(connect(&h, json!({"kind": "eventkit"})).await).await;
    assert_eq!((s, code.as_str()), (501, "unsupported"));
}

/// calendar-read "Wrong password" (over the API: nothing stored).
#[tokio::test]
async fn wrong_password() {
    let e = env().await;
    let r = connect(
        &e.h,
        json!({"kind": "caldav", "url": "https://dav.example.com/", "username": "me", "password": "nope"}),
    )
    .await;
    let (s, code, msg) = error_code(r).await;
    assert_eq!((s, code.as_str()), (400, "auth_failed"));
    assert!(!msg.contains("nope"));
    let l: CalendarAccountList =
        e.h.get("/v1/calendar/accounts")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
    assert!(l.accounts.is_empty());
}

/// calendar-read "Plain HTTP refused".
#[tokio::test]
async fn plain_http_refused() {
    let e = env().await;
    let r = connect(
        &e.h,
        json!({"kind": "caldav", "url": "http://caldav.example.com/", "username": "me", "password": "app-password"}),
    )
    .await;
    let (s, code, _) = error_code(r).await;
    assert_eq!((s, code.as_str()), (400, "invalid_request"));
    assert_eq!(e.factory.discoveries.load(Ordering::SeqCst), 0);
}

/// The password goes to the secret store, never into answers.
#[tokio::test]
async fn password_kept_secret() {
    let e = env().await;
    let a = connect_dav(&e.h).await;
    assert_eq!(
        e.secrets
            .get(&format!("calendar:{}", a.account.id))
            .unwrap()
            .as_deref(),
        Some("app-password")
    );
    let body =
        e.h.get("/v1/calendar/accounts")
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
    assert!(!body.contains("app-password"));
    assert!(body.contains("\"username\":\"me\""));
}

/// calendar-read "Fresh cache answers".
#[tokio::test]
async fn fresh_cache_answers() {
    let e = env().await;
    connect_dav(&e.h).await;
    let a = events(&e.h, "?from=2026-12-02").await;
    let b = events(&e.h, "?from=2026-12-02T10:00&to=2026-12-02T12:00").await;
    assert_eq!(e.dav.queries(), 1);
    assert_eq!(a.events.len(), 5);
    assert!(!b.stale);
    // 16 minutes later the source is asked again
    e.clock.fetch_add(16 * 60 * 1_000_000, Ordering::SeqCst);
    events(&e.h, "?from=2026-12-02").await;
    assert_eq!(e.dav.queries(), 2);
}

/// calendar-read "Offline source gives stale data".
#[tokio::test]
async fn offline_source_gives_stale_data() {
    let e = env().await;
    connect_dav(&e.h).await;
    let first = events(&e.h, "?from=2026-12-02").await;
    e.clock.fetch_add(20 * 60 * 1_000_000, Ordering::SeqCst);
    e.dav.set_failing(true);
    let v = events(&e.h, "?from=2026-12-02").await;
    assert!(v.stale);
    assert_eq!(v.issues.len(), 1);
    assert_eq!(v.issues[0].code, "unavailable");
    assert_eq!(v.events, first.events);
    let l: CalendarAccountList =
        e.h.get("/v1/calendar/accounts")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
    assert!(l.accounts[0].last_error.is_some());
}

/// calendar-read "Disconnect forgets".
#[tokio::test]
async fn disconnect_forgets() {
    let e = env().await;
    let a = connect_dav(&e.h).await;
    events(&e.h, "?from=2026-12-02").await;
    let r =
        e.h.http
            .delete(e.h.url(&format!("/v1/calendar/accounts/{}", a.account.id)))
            .bearer_auth(&e.h.token)
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 200);
    let l: CalendarList =
        e.h.get("/v1/calendar/calendars")
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
    assert!(l.calendars.is_empty());
    assert!(events(&e.h, "?from=2026-12-02").await.events.is_empty());
    assert_eq!(
        e.secrets
            .get(&format!("calendar:{}", a.account.id))
            .unwrap(),
        None
    );
}

/// calendar-read "Unknown account".
#[tokio::test]
async fn unknown_account() {
    let e = env().await;
    let r =
        e.h.http
            .delete(e.h.url("/v1/calendar/accounts/nope"))
            .bearer_auth(&e.h.token)
            .send()
            .await
            .unwrap();
    let (s, code, _) = error_code(r).await;
    assert_eq!((s, code.as_str()), (404, "not_found"));
}

/// calendar-read "Merged busy time".
#[tokio::test]
async fn merged_busy_time() {
    let e = env().await;
    connect_dav(&e.h).await;
    let r =
        e.h.get("/v1/calendar/freebusy?from=2026-12-02")
            .send()
            .await
            .unwrap();
    assert_eq!(r.status(), 200);
    let fb: FreeBusy = r.json().await.unwrap();
    assert_eq!(fb.busy.len(), 1, "{fb:?}");
    assert_eq!(fb.busy[0].start, "2026-12-02T10:00:00+03:00");
    assert_eq!(fb.busy[0].end, "2026-12-02T12:00:00+03:00");
    assert_eq!(fb.zone, "Europe/Moscow");
}

/// calendar-read "Events listed in order".
#[tokio::test]
async fn events_listed_in_order() {
    let e = env().await;
    connect_dav(&e.h).await;
    let v = events(&e.h, "?from=2026-12-02&to=2026-12-02").await;
    let titles: Vec<&str> = v.events.iter().map(|e| e.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "День рождения Олега",
            "Стоматолог",
            "Созвон",
            "Обед (свободен)",
            "Отменено"
        ]
    );
    let bday = &v.events[0];
    assert!(bday.all_day);
    assert_eq!(
        (bday.start.as_str(), bday.end.as_str()),
        ("2026-12-02", "2026-12-02")
    );
    assert!(!bday.busy);
    assert_eq!(v.events[1].calendar, "Work");
    assert_eq!(v.events[4].status, "cancelled");
    // only one calendar
    let cal = &v.events[1].calendar_id;
    assert_eq!(
        events(&e.h, &format!("?from=2026-12-02&calendar={cal}"))
            .await
            .events
            .len(),
        5
    );
    assert!(
        events(&e.h, "?from=2026-12-02&calendar=cal_none")
            .await
            .events
            .is_empty()
    );
}

/// calendar-read "Range too long".
#[tokio::test]
async fn range_too_long() {
    let e = env().await;
    for q in [
        "?from=2026-01-01&to=2026-12-31",
        "?from=2026-12-03&to=2026-12-02",
        "?from=tomorrow",
    ] {
        let r =
            e.h.get(&format!("/v1/calendar/events{q}"))
                .send()
                .await
                .unwrap();
        let (s, code, _) = error_code(r).await;
        assert_eq!((s, code.as_str()), (400, "invalid_request"), "{q}");
    }
}

async fn enable_module(h: &Harness) {
    let r = h
        .http
        .patch(h.url("/v1/settings"))
        .bearer_auth(&h.token)
        .json(&json!({"modules": {"productivity": {"enabled": true}}}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
}

fn names(c: &common::Call) -> Vec<String> {
    c.req.tools.iter().map(|t| t.name.clone()).collect()
}

/// calendar-read "Tool reads events".
#[tokio::test]
async fn tool_reads_events() {
    let e = env().await;
    connect_dav(&e.h).await;
    enable_module(&e.h).await;
    let t = e.h.create().await;
    e.h.say(&t.id, "что у меня завтра в календаре?", Some(M))
        .await;
    let c = e.h.calls.next().await;
    assert!(names(&c).contains(&"calendar_events".to_string()));
    c.call_tools(&[("c1", "calendar_events", json!({"from": "2026-12-02"}))]);
    let c = e.h.calls.next().await;
    let (text, is_error) = c.result("c1");
    assert!(!is_error, "{text}");
    assert!(
        text.starts_with("<<<DATA source=tool:calendar_events>>>"),
        "{text}"
    );
    assert!(text.contains("Стоматолог"), "{text}");
    assert!(text.contains("2026-12-02T10:00:00+03:00"), "{text}");
    c.answer(&["Завтра в 10:00 стоматолог."]);
    e.h.wait_until(&t.id, is_end).await;
}

/// The tool refuses long ranges and says when nothing is connected.
#[tokio::test]
async fn tool_limits() {
    let e = env().await;
    enable_module(&e.h).await;
    let t = e.h.create().await;
    e.h.say(&t.id, "что в календаре?", Some(M)).await;
    let c = e.h.calls.next().await;
    c.call_tools(&[("c1", "calendar_events", json!({"from": "2026-12-02"}))]);
    let c = e.h.calls.next().await;
    let (text, _) = c.result("c1");
    assert!(text.contains("lh calendar connect"), "{text}");
    c.answer(&["ok"]);
    e.h.wait_until(&t.id, is_end).await;
    connect_dav(&e.h).await;
    e.h.say(&t.id, "а за два месяца?", Some(M)).await;
    let c = e.h.calls.next().await;
    c.call_tools(&[(
        "c2",
        "calendar_events",
        json!({"from": "2026-12-01", "to": "2027-01-31"}),
    )]);
    let c = e.h.calls.next().await;
    let (text, is_error) = c.result("c2");
    assert!(is_error, "{text}");
    assert!(text.contains("31 days"), "{text}");
    c.answer(&["ok"]);
    e.h.wait_until(&t.id, is_end).await;
}

/// calendar-read "Tool hidden with the module off".
#[tokio::test]
async fn tool_hidden_with_the_module_off() {
    let e = env().await;
    connect_dav(&e.h).await;
    let t = e.h.create().await;
    e.h.say(&t.id, "что у меня завтра?", Some(M)).await;
    let c = e.h.calls.next().await;
    assert!(!names(&c).contains(&"calendar_events".to_string()));
    c.answer(&["ok"]);
    e.h.wait_until(&t.id, is_end).await;
}
