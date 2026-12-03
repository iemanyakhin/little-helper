//! EventKit through a helper process: `/usr/bin/osascript` running a JavaScript-for-Automation
//! program over the Objective-C bridge (ADR 0008; change fix-acceptance-2026-12-03). No
//! `unsafe` code and no Objective-C bindings in the workspace: the helper reads the store and
//! prints JSON, the daemon parses it.
//!
//! The helper is a child of `lhd`, so macOS attributes its calendar access to `lhd` (the
//! responsible process) and the permission the user gave `lhd` applies.
//!
//! - `status`, `request`, `calendars`, `events <start> <end> <ids-json>` print one JSON value
//!   and exit;
//! - `watch` observes `EKEventStoreChangedNotification`, serves its own main run loop, prints
//!   `ready` once and `changed` per notification, and exits when its parent is gone.
//!
//! Parsing is plain Rust and is tested on every OS; running the helper needs macOS.

use std::io::BufRead;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde::Deserialize;

use super::{
    Access, EkAttendee, EkAvailability, EkCalendar, EkEvent, EkStatus, EventStore, EventStoreError,
    OnChange,
};

/// The JXA program (`osascript -l JavaScript -e <it> <command> [args]`).
pub const SCRIPT: &str = r#"
ObjC.import('Foundation'); ObjC.import('EventKit');
ObjC.bindFunction('getppid', ['int', []]);
function str(v) { return (v === undefined || v === null || v.isNil()) ? null : ObjC.unwrap(v); }
function status() { return Number($.EKEventStore.authorizationStatusForEntityType(0)); }
function out(line) {
  $.NSFileHandle.fileHandleWithStandardOutput.writeData($(line + '\n').dataUsingEncoding($.NSUTF8StringEncoding));
}
function spin(seconds) {
  $.NSRunLoop.currentRunLoop.runModeBeforeDate($.NSDefaultRunLoopMode, $.NSDate.dateWithTimeIntervalSinceNow(seconds));
}
function calendars(store) {
  const all = store.calendarsForEntityType(0); const list = [];
  for (let i = 0; i < all.count; i++) {
    const c = all.objectAtIndex(i);
    list.push({ cal: c, id: str(c.calendarIdentifier), title: str(c.title) || '',
      source: c.source.isNil() ? null : str(c.source.title) });
  }
  return list;
}
function event(e) {
  const att = [];
  const a = e.attendees;
  if (!a.isNil()) {
    for (let j = 0; j < a.count; j++) {
      const x = a.objectAtIndex(j);
      if (x.isCurrentUser) continue;
      att.push({ name: str(x.name), url: x.URL.isNil() ? null : str(x.URL.absoluteString) });
    }
  }
  return {
    calendar_id: e.calendar.isNil() ? '' : str(e.calendar.calendarIdentifier),
    uid: str(e.calendarItemExternalIdentifier) || str(e.eventIdentifier) || str(e.calendarItemIdentifier) || '',
    title: str(e.title) || '',
    location: str(e.location),
    start: Number(e.startDate.timeIntervalSince1970),
    end: Number(e.endDate.timeIntervalSince1970),
    all_day: !!e.allDay,
    tz: e.timeZone.isNil() ? null : str(e.timeZone.name),
    status: Number(e.status),
    availability: Number(e.availability),
    recurring: !!e.hasRecurrenceRules,
    attendees: att,
  };
}
function run(argv) {
  const cmd = argv[0];
  if (cmd === 'status') return JSON.stringify({ status: status() });
  if (cmd === 'request') {
    if (status() !== 0) return JSON.stringify({ status: status() });
    const store = $.EKEventStore.alloc.init;
    const done = function (granted, error) {};
    if (store.respondsToSelector('requestFullAccessToEventsWithCompletion:')) store.requestFullAccessToEventsWithCompletion(done);
    else store.requestAccessToEntityTypeCompletion(0, done);
    const until = Date.now() + Number(argv[1] || 300) * 1000;
    while (status() === 0 && Date.now() < until) spin(0.5);
    return JSON.stringify({ status: status(), answered: status() !== 0 });
  }
  if (cmd === 'calendars') {
    const store = $.EKEventStore.alloc.init;
    return JSON.stringify({ calendars: calendars(store).map(c => ({ id: c.id, title: c.title, source: c.source })) });
  }
  if (cmd === 'events') {
    const store = $.EKEventStore.alloc.init;
    const wanted = JSON.parse(argv[3] || '[]');
    const all = calendars(store);
    const chosen = all.filter(c => wanted.length === 0 || wanted.indexOf(c.id) >= 0);
    const res = { visible: all.map(c => c.id), events: [] };
    if (chosen.length === 0) return JSON.stringify(res);
    const from = $.NSDate.dateWithTimeIntervalSince1970(Number(argv[1]));
    const to = $.NSDate.dateWithTimeIntervalSince1970(Number(argv[2]));
    const p = store.predicateForEventsWithStartDateEndDateCalendars(from, to, $(chosen.map(c => c.cal)));
    const found = store.eventsMatchingPredicate(p);
    for (let i = 0; i < found.count; i++) {
      res.events.push(event(found.objectAtIndex(i)));
    }
    return JSON.stringify(res);
  }
  if (cmd === 'watch') {
    ObjC.registerSubclass({ name: 'LHCalendarObserver', methods: { 'changed:': {
      types: ['void', ['id']], implementation: function (n) { out('changed'); } } } });
    const store = $.EKEventStore.alloc.init;
    const o = $.LHCalendarObserver.alloc.init;
    $.NSNotificationCenter.defaultCenter.addObserverSelectorNameObject(o, 'changed:', 'EKEventStoreChangedNotification', store);
    out('ready');
    while ($.getppid() !== 1) spin(5);
    return '';
  }
  if (cmd === 'selftest') {
    // an unsaved event in memory: checks the field reads without the user's data
    const store = $.EKEventStore.alloc.init;
    const e = $.EKEvent.eventWithEventStore(store);
    e.title = 'Проверка'; e.location = 'Офис';
    e.startDate = $.NSDate.dateWithTimeIntervalSince1970(1764750000);
    e.endDate = $.NSDate.dateWithTimeIntervalSince1970(1764753600);
    e.timeZone = $.NSTimeZone.timeZoneWithName('Europe/Moscow');
    return JSON.stringify({ visible: [], events: [event(e)] });
  }
  throw new Error('unknown command ' + cmd);
}
"#;

/// The helper interpreter.
const OSASCRIPT: &str = "/usr/bin/osascript";
/// Longest wait for a read (`calendars`, `events`).
const READ_TIMEOUT: Duration = Duration::from_secs(60);
/// How long `request` waits for the user to answer the dialog.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);
/// Pause before the watcher restarts a helper that exited.
const WATCH_RESTART: Duration = Duration::from_secs(30);

/// `EKAuthorizationStatus` as a number.
pub fn access(code: i64) -> Access {
    match code {
        0 => Access::NotDetermined,
        1 => Access::Restricted,
        2 => Access::Denied,
        3 => Access::FullAccess,
        4 => Access::WriteOnly,
        _ => Access::Restricted,
    }
}

#[derive(Deserialize)]
struct StatusOut {
    status: i64,
}

#[derive(Deserialize)]
struct CalendarsOut {
    calendars: Vec<CalOut>,
}

#[derive(Deserialize)]
struct CalOut {
    id: Option<String>,
    title: String,
    source: Option<String>,
}

#[derive(Deserialize)]
struct EventsOut {
    visible: Vec<String>,
    events: Vec<EventOut>,
}

#[derive(Deserialize)]
struct EventOut {
    calendar_id: String,
    uid: String,
    title: String,
    location: Option<String>,
    start: f64,
    end: f64,
    all_day: bool,
    tz: Option<String>,
    status: i64,
    availability: i64,
    recurring: bool,
    #[serde(default)]
    attendees: Vec<AttendeeOut>,
}

#[derive(Deserialize)]
struct AttendeeOut {
    name: Option<String>,
    url: Option<String>,
}

fn bad(e: impl std::fmt::Display) -> EventStoreError {
    EventStoreError::Other(format!("unexpected answer from the calendar helper: {e}"))
}

/// The status a `status` or `request` answer reports.
pub fn parse_status(json: &str) -> Result<Access, EventStoreError> {
    let s: StatusOut = serde_json::from_str(json.trim()).map_err(bad)?;
    Ok(access(s.status))
}

/// Calendars of a `calendars` answer.
pub fn parse_calendars(json: &str) -> Result<Vec<EkCalendar>, EventStoreError> {
    let c: CalendarsOut = serde_json::from_str(json.trim()).map_err(bad)?;
    Ok(c.calendars
        .into_iter()
        .filter_map(|c| {
            Some(EkCalendar {
                id: c.id?,
                title: c.title,
                source: c.source,
            })
        })
        .collect())
}

/// Events of an `events` answer for the `wanted` calendars (all when empty). None of the
/// wanted calendars visible is an error, not an empty day (see [`super::pick_calendars`]).
pub fn parse_events(json: &str, wanted: &[String]) -> Result<Vec<EkEvent>, EventStoreError> {
    let e: EventsOut = serde_json::from_str(json.trim()).map_err(bad)?;
    super::pick_calendars(&e.visible, wanted)?;
    Ok(e.events
        .into_iter()
        .map(|e| EkEvent {
            calendar_id: e.calendar_id,
            uid: e.uid,
            title: e.title,
            location: e.location.filter(|s| !s.is_empty()),
            start: e.start,
            end: e.end,
            all_day: e.all_day,
            tz: e.tz,
            status: match e.status {
                1 => EkStatus::Confirmed,
                2 => EkStatus::Tentative,
                3 => EkStatus::Cancelled,
                _ => EkStatus::None,
            },
            availability: match e.availability {
                0 => EkAvailability::Busy,
                1 => EkAvailability::Free,
                2 => EkAvailability::Tentative,
                3 => EkAvailability::Unavailable,
                _ => EkAvailability::NotSupported,
            },
            recurring: e.recurring,
            attendees: e
                .attendees
                .into_iter()
                .map(|a| EkAttendee {
                    name: a.name.filter(|n| !n.trim().is_empty()),
                    email: a.url.as_deref().and_then(super::mailto),
                })
                .collect(),
        })
        .collect())
}

/// The system store through the helper.
pub struct EventKit {
    osascript: PathBuf,
}

impl Default for EventKit {
    fn default() -> Self {
        EventKit::new()
    }
}

impl EventKit {
    pub fn new() -> EventKit {
        EventKit {
            osascript: PathBuf::from(OSASCRIPT),
        }
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(&self.osascript);
        c.args(["-l", "JavaScript", "-e", SCRIPT]).args(args);
        c
    }

    /// Run one helper command; its stdout.
    fn run(&self, args: &[&str], budget: Duration) -> Result<String, EventStoreError> {
        let mut child = self
            .command(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| EventStoreError::Other(format!("cannot start {OSASCRIPT}: {e}")))?;
        let mut out = child.stdout.take();
        let mut err = child.stderr.take();
        let r_out = std::thread::spawn(move || {
            let mut s = String::new();
            if let Some(o) = out.as_mut() {
                let _ = std::io::Read::read_to_string(o, &mut s);
            }
            s
        });
        let r_err = std::thread::spawn(move || {
            let mut s = String::new();
            if let Some(o) = err.as_mut() {
                let _ = std::io::Read::read_to_string(o, &mut s);
            }
            s
        });
        let start = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let out = r_out.join().unwrap_or_default();
                    let err = r_err.join().unwrap_or_default();
                    return if status.success() {
                        Ok(out)
                    } else {
                        Err(EventStoreError::Other(format!(
                            "the calendar helper failed: {}",
                            err.trim()
                        )))
                    };
                }
                Ok(None) if start.elapsed() < budget => {
                    std::thread::sleep(Duration::from_millis(20))
                }
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(EventStoreError::Timeout);
                }
                Err(e) => return Err(EventStoreError::Other(e.to_string())),
            }
        }
    }

    fn require_full(&self) -> Result<(), EventStoreError> {
        match self.status() {
            Access::FullAccess => Ok(()),
            a => Err(EventStoreError::PermissionDenied(a)),
        }
    }

    /// Start one `watch` helper; its lines go to `on_change`. Returns once it printed `ready`.
    fn spawn_watch(&self, on_change: &OnChange) -> Result<Child, EventStoreError> {
        let mut child = self
            .command(&["watch"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| EventStoreError::Other(format!("cannot start {OSASCRIPT}: {e}")))?;
        let out = child
            .stdout
            .take()
            .ok_or_else(|| EventStoreError::Other("the calendar helper has no output".into()))?;
        let (tx, rx) = mpsc::channel();
        let cb = on_change.clone();
        std::thread::Builder::new()
            .name("eventkit-changes".into())
            .spawn(move || {
                for line in std::io::BufReader::new(out).lines() {
                    match line.as_deref().map(str::trim) {
                        Ok("ready") => {
                            let _ = tx.send(());
                        }
                        Ok("changed") => cb(),
                        Ok(_) => {}
                        Err(_) => break,
                    }
                }
            })
            .map_err(|e| EventStoreError::Other(format!("cannot read the calendar helper: {e}")))?;
        match rx.recv_timeout(Duration::from_secs(20)) {
            Ok(()) => Ok(child),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                Err(EventStoreError::Other(
                    "the EventKit observer did not start".into(),
                ))
            }
        }
    }
}

impl EventStore for EventKit {
    fn status(&self) -> Access {
        match self.run(&["status"], Duration::from_secs(20)) {
            Ok(o) => parse_status(&o).unwrap_or(Access::Restricted),
            Err(e) => {
                tracing::warn!("calendar access status unknown: {e}");
                Access::Restricted
            }
        }
    }

    fn request_access(&self) -> Result<Access, EventStoreError> {
        let secs = REQUEST_TIMEOUT.as_secs().to_string();
        let out = self.run(
            &["request", &secs],
            REQUEST_TIMEOUT + Duration::from_secs(30),
        )?;
        match parse_status(&out)? {
            Access::NotDetermined => Err(EventStoreError::Timeout),
            a => Ok(a),
        }
    }

    fn calendars(&self) -> Result<Vec<EkCalendar>, EventStoreError> {
        self.require_full()?;
        parse_calendars(&self.run(&["calendars"], READ_TIMEOUT)?)
    }

    fn events(
        &self,
        start: f64,
        end: f64,
        calendar_ids: &[String],
    ) -> Result<Vec<EkEvent>, EventStoreError> {
        self.require_full()?;
        let ids = serde_json::to_string(calendar_ids).map_err(bad)?;
        let out = self.run(
            &["events", &start.to_string(), &end.to_string(), &ids],
            READ_TIMEOUT,
        )?;
        parse_events(&out, calendar_ids)
    }

    /// A long-lived helper observes the store; when it exits it is started again after
    /// [`WATCH_RESTART`], for the life of the daemon.
    fn watch(&self, on_change: OnChange) -> Result<(), EventStoreError> {
        let first = self.spawn_watch(&on_change)?;
        let me = EventKit {
            osascript: self.osascript.clone(),
        };
        std::thread::Builder::new()
            .name("eventkit-watch".into())
            .spawn(move || {
                let mut child = first;
                loop {
                    let status = child.wait();
                    tracing::warn!(
                        ?status,
                        "the EventKit observer exited; restarting in {WATCH_RESTART:?}"
                    );
                    loop {
                        std::thread::sleep(WATCH_RESTART);
                        match me.spawn_watch(&on_change) {
                            Ok(c) => {
                                child = c;
                                break;
                            }
                            Err(e) => tracing::warn!("the EventKit observer did not restart: {e}"),
                        }
                    }
                }
            })
            .map_err(|e| {
                EventStoreError::Other(format!("cannot start the EventKit observer: {e}"))
            })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_codes() {
        assert_eq!(parse_status(r#"{"status":3}"#).unwrap(), Access::FullAccess);
        assert_eq!(
            parse_status("{\"status\":0,\"answered\":false}\n").unwrap(),
            Access::NotDetermined
        );
        assert_eq!(access(2), Access::Denied);
        assert_eq!(access(4), Access::WriteOnly);
        assert_eq!(access(9), Access::Restricted);
        assert!(parse_status("execution error").is_err());
    }

    #[test]
    fn calendars_parse() {
        let c = parse_calendars(
            r#"{"calendars":[{"id":"c1","title":"Work","source":"iCloud"},{"id":null,"title":"x","source":null}]}"#,
        )
        .unwrap();
        assert_eq!(
            c,
            [EkCalendar {
                id: "c1".into(),
                title: "Work".into(),
                source: Some("iCloud".into())
            }]
        );
    }

    /// Scenario: EventKit read through the helper keeps every field (fix-acceptance-2026-12-03).
    #[test]
    fn eventkit_read_through_the_helper_keeps_every_field() {
        let json = r#"{"visible":["c1","c2"],"events":[{"calendar_id":"c1","uid":"u1","title":"Кофе","location":"","start":1764750000,"end":1764753600,"all_day":false,"tz":"Europe/Moscow","status":1,"availability":0,"recurring":true,"attendees":[{"name":"Иван Петров","url":"MAILTO:Ivan@Example.com"},{"name":" ","url":null},{"name":"Room","url":"https://x"}]}]}"#;
        let e = parse_events(json, &["c1".into()]).unwrap();
        assert_eq!(e.len(), 1);
        let e = &e[0];
        assert_eq!((e.uid.as_str(), e.title.as_str()), ("u1", "Кофе"));
        assert_eq!(e.location, None);
        assert_eq!(e.tz.as_deref(), Some("Europe/Moscow"));
        assert_eq!(e.status, EkStatus::Confirmed);
        assert_eq!(e.availability, EkAvailability::Busy);
        assert!(e.recurring && !e.all_day);
        assert_eq!(e.start, 1_764_750_000.0);
        assert_eq!(
            e.attendees,
            [
                EkAttendee {
                    name: Some("Иван Петров".into()),
                    email: Some("ivan@example.com".into())
                },
                EkAttendee::default(),
                EkAttendee {
                    name: Some("Room".into()),
                    email: None
                }
            ]
        );
        // none of the wanted calendars visible: an error, not an empty day
        assert!(matches!(
            parse_events(r#"{"visible":[],"events":[]}"#, &["c1".into()]),
            Err(EventStoreError::NoCalendarsVisible(_))
        ));
        assert!(
            parse_events(r#"{"visible":[],"events":[]}"#, &[])
                .unwrap()
                .is_empty()
        );
    }

    /// The program parses and answers `status` without touching the user's data (no dialog:
    /// only the access request can show one).
    #[cfg(target_os = "macos")]
    #[test]
    fn helper_answers_status() {
        let ek = EventKit::new();
        let out = ek.run(&["status"], Duration::from_secs(30)).unwrap();
        parse_status(&out).unwrap();
    }

    /// The field reads of the program on an unsaved in-memory event (no access needed).
    #[cfg(target_os = "macos")]
    #[test]
    fn helper_reads_event_fields() {
        let ek = EventKit::new();
        let out = ek.run(&["selftest"], Duration::from_secs(30)).unwrap();
        let e = parse_events(&out, &[]).unwrap_or_else(|e| panic!("{e}: {out}"));
        assert_eq!(e.len(), 1, "{out}");
        assert_eq!(e[0].title, "Проверка");
        assert_eq!(e[0].location.as_deref(), Some("Офис"));
        assert_eq!((e[0].start, e[0].end), (1_764_750_000.0, 1_764_753_600.0));
        assert_eq!(e[0].tz.as_deref(), Some("Europe/Moscow"));
        assert!(!e[0].all_day && !e[0].recurring && e[0].attendees.is_empty());
    }
}
