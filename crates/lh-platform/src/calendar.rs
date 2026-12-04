//! The system calendar store (EventKit on macOS) behind [`EventStore`] (spec: calendar-read,
//! "EventKit access only on explicit connect"; add-calendar-read design §4).
//!
//! Plain data in, plain data out, so the adapter in `lh-calendar` and the daemon are tested on any
//! OS with [`FakeEventStore`]. Only [`system`] touches EventKit, and only [`EventStore::request_access`]
//! can show the system permission dialog; callers use it on an explicit user action.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

pub mod eventkit_jxa;

/// Calendar authorization as the system reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    NotDetermined,
    Restricted,
    Denied,
    FullAccess,
    WriteOnly,
}

impl Access {
    pub fn as_str(self) -> &'static str {
        match self {
            Access::NotDetermined => "not_determined",
            Access::Restricted => "restricted",
            Access::Denied => "denied",
            Access::FullAccess => "full_access",
            Access::WriteOnly => "write_only",
        }
    }
}

/// A calendar of the system store.
#[derive(Debug, Clone, PartialEq)]
pub struct EkCalendar {
    pub id: String,
    pub title: String,
    /// Account the calendar belongs to ("iCloud", "Exchange", "On My Mac").
    pub source: Option<String>,
}

/// Event status (EKEventStatus).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EkStatus {
    None,
    Confirmed,
    Tentative,
    Cancelled,
}

/// Event availability (EKEventAvailability); `NotSupported` when the calendar has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EkAvailability {
    NotSupported,
    Busy,
    Free,
    Tentative,
    Unavailable,
}

/// One occurrence as EventKit returns it (recurrences are already expanded).
#[derive(Debug, Clone, PartialEq)]
pub struct EkEvent {
    pub calendar_id: String,
    /// `calendarItemExternalIdentifier` (the iCalendar UID when there is one), else the
    /// event identifier.
    pub uid: String,
    pub title: String,
    pub location: Option<String>,
    /// Seconds since the Unix epoch.
    pub start: f64,
    pub end: f64,
    pub all_day: bool,
    /// IANA name of the event's zone; `None` for floating events.
    pub tz: Option<String>,
    pub status: EkStatus,
    pub availability: EkAvailability,
    pub recurring: bool,
    /// Invited people except the user (`EKParticipant`: name and `mailto:` URL).
    pub attendees: Vec<EkAttendee>,
}

/// One attendee of an event (change add-people-v0).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EkAttendee {
    pub name: Option<String>,
    /// The `mailto:` address without the scheme, when the URL is one.
    pub email: Option<String>,
}

/// The address of a `mailto:` URL (case of the scheme ignored), else `None`.
pub fn mailto(url: &str) -> Option<String> {
    let u = url.trim();
    let rest = u
        .get(..7)
        .filter(|p| p.eq_ignore_ascii_case("mailto:"))
        .map(|_| &u[7..])?;
    let addr = rest.split('?').next().unwrap_or("").trim();
    (addr.contains('@')).then(|| addr.to_lowercase())
}

/// What to do about calendar access `a` (error texts, `lh doctor`; fix-calendar-access).
///
/// macOS keys the permission of a bare executable such as `lhd` by its path (and code
/// requirement). A grant shown in System Settings may belong to another path (an older
/// service binary), so the new `lhd` is `not_determined` although the switch looks on; the
/// daemon never asks on its own, only `lh calendar connect eventkit` does.
pub fn access_hint(a: Access) -> String {
    match a {
        Access::FullAccess => "full access to calendars".into(),
        Access::NotDetermined => "no access to calendars (not_determined): macOS has not asked yet for this lhd binary (permissions follow the binary path, so an entry in System Settings may belong to an older lhd); run `lh calendar connect eventkit` and allow access in the dialog".into(),
        Access::Denied => "no access to calendars (denied); turn on lhd in System Settings → Privacy & Security → Calendars (if it is already on, turn it off and on again or remove it and run `lh calendar connect eventkit`)".into(),
        Access::Restricted => "no access to calendars (restricted): a device policy blocks it, or the calendar helper could not run (see `lh service logs`)".into(),
        Access::WriteOnly => "no access to calendars (write_only): Little Helper needs full access; switch lhd to «Full Access» in System Settings → Privacy & Security → Calendars".into(),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventStoreError {
    /// No EventKit on this system.
    Unsupported,
    /// Access is not `FullAccess`.
    PermissionDenied(Access),
    /// The access request did not finish (no answer in time).
    Timeout,
    /// The store sees none of the wanted calendars (not connected to the calendar daemon yet;
    /// see [`pick_calendars`]). Worth one retry with a new store.
    NoCalendarsVisible(String),
    Other(String),
}

impl std::fmt::Display for EventStoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EventStoreError::Unsupported => write!(f, "EventKit is only available on macOS"),
            EventStoreError::PermissionDenied(a) => write!(f, "{}", access_hint(*a)),
            EventStoreError::Timeout => write!(f, "the calendar access request got no answer"),
            EventStoreError::NoCalendarsVisible(m) | EventStoreError::Other(m) => write!(f, "{m}"),
        }
    }
}

impl std::error::Error for EventStoreError {}

/// The system calendar store. Calls block; run them off the async runtime.
pub trait EventStore: Send + Sync {
    /// Whether EventKit exists here at all.
    fn supported(&self) -> bool {
        true
    }
    /// Current authorization; never shows a dialog.
    fn status(&self) -> Access;
    /// Ask the user for full access (shows the system dialog when undecided). Only for an
    /// explicit user action such as `lh calendar connect eventkit`.
    fn request_access(&self) -> Result<Access, EventStoreError>;
    /// Event calendars. Fails unless access is `FullAccess`.
    fn calendars(&self) -> Result<Vec<EkCalendar>, EventStoreError>;
    /// Occurrences overlapping `[start, end)` (Unix seconds) in the given calendars (all when
    /// empty). Fails unless access is `FullAccess`.
    fn events(
        &self,
        start: f64,
        end: f64,
        calendar_ids: &[String],
    ) -> Result<Vec<EkEvent>, EventStoreError>;
    /// Call `on_change` whenever the store reports a change (EventKit:
    /// `EKEventStoreChangedNotification`), from a thread of the store's own, for the life of
    /// the process. Never shows a dialog. Stores without notifications answer `Unsupported`.
    fn watch(&self, on_change: OnChange) -> Result<(), EventStoreError> {
        let _ = on_change;
        Err(EventStoreError::Unsupported)
    }
}

/// Run `program` (the daemon) and exit the process with its exit code.
///
/// Until change fix-acceptance-2026-12-03 `lhd` served the main run loop here for in-process
/// EventKit change notifications. EventKit now runs in a helper process with its own run loop
/// ([`eventkit_jxa`], ADR 0008), so the daemon needs none; the function stays as `lhd`'s single
/// entry point.
pub fn run_with_main_run_loop<F>(program: F) -> !
where
    F: FnOnce() -> i32 + Send + 'static,
{
    std::process::exit(program())
}

/// Callback of [`EventStore::watch`].
pub type OnChange = std::sync::Arc<dyn Fn() + Send + Sync>;

/// Indexes of the `visible` calendars to read for `wanted` ids (all when `wanted` is empty).
///
/// EventKit does not fail when a store cannot see its calendars (the store is not connected to
/// the calendar daemon yet): it answers with no calendars and no events. Reading then would
/// report an empty day, and the daemon would cache it as fresh. So asking for calendars and
/// seeing none of them is an error, not an empty result (add-daily-brief, live fix 2026-12-02).
/// Some of them missing is normal: a calendar was deleted.
pub fn pick_calendars(
    visible: &[String],
    wanted: &[String],
) -> Result<Vec<usize>, EventStoreError> {
    let picked: Vec<usize> = visible
        .iter()
        .enumerate()
        .filter(|(_, id)| wanted.is_empty() || wanted.contains(id))
        .map(|(i, _)| i)
        .collect();
    if picked.is_empty() && !wanted.is_empty() {
        return Err(EventStoreError::NoCalendarsVisible(format!(
            "the system calendar store sees none of the {} connected calendars ({} visible); not read",
            wanted.len(),
            visible.len()
        )));
    }
    Ok(picked)
}

/// The store of this system: EventKit on macOS, [`Unsupported`] elsewhere. Creating it does not
/// touch EventKit; the first call does.
pub fn system() -> std::sync::Arc<dyn EventStore> {
    #[cfg(target_os = "macos")]
    {
        std::sync::Arc::new(eventkit_jxa::EventKit::new())
    }
    #[cfg(not(target_os = "macos"))]
    {
        std::sync::Arc::new(Unsupported)
    }
}

/// No system calendar store (Linux, tests).
#[derive(Debug, Default, Clone, Copy)]
pub struct Unsupported;

impl EventStore for Unsupported {
    fn supported(&self) -> bool {
        false
    }
    fn status(&self) -> Access {
        Access::Restricted
    }
    fn request_access(&self) -> Result<Access, EventStoreError> {
        Err(EventStoreError::Unsupported)
    }
    fn calendars(&self) -> Result<Vec<EkCalendar>, EventStoreError> {
        Err(EventStoreError::Unsupported)
    }
    fn events(&self, _: f64, _: f64, _: &[String]) -> Result<Vec<EkEvent>, EventStoreError> {
        Err(EventStoreError::Unsupported)
    }
}

/// Callbacks registered with [`FakeEventStore`]'s `watch`.
#[derive(Default)]
struct Watchers(Mutex<Vec<OnChange>>);

impl std::fmt::Debug for Watchers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Watchers({})", self.0.lock().expect("fake").len())
    }
}

/// A scripted store for tests: status, the answer to a request, calendars and events.
#[derive(Debug)]
pub struct FakeEventStore {
    status: Mutex<Access>,
    /// What the user answers when asked.
    answer: Access,
    calendars: Vec<EkCalendar>,
    events: Mutex<Vec<EkEvent>>,
    requests: AtomicUsize,
    reads: AtomicUsize,
    /// Sees no calendars, as an EventKit store not connected to its daemon.
    blind: AtomicBool,
    /// Blind for this many more event reads.
    blind_reads: AtomicUsize,
    watchers: Watchers,
}

impl FakeEventStore {
    pub fn new(status: Access, answer: Access) -> FakeEventStore {
        FakeEventStore {
            status: Mutex::new(status),
            answer,
            calendars: Vec::new(),
            events: Mutex::new(Vec::new()),
            requests: AtomicUsize::new(0),
            reads: AtomicUsize::new(0),
            blind: AtomicBool::new(false),
            blind_reads: AtomicUsize::new(0),
            watchers: Watchers::default(),
        }
    }

    pub fn with_calendar(mut self, id: &str, title: &str) -> FakeEventStore {
        self.calendars.push(EkCalendar {
            id: id.into(),
            title: title.into(),
            source: Some("iCloud".into()),
        });
        self
    }

    pub fn with_event(self, e: EkEvent) -> FakeEventStore {
        self.events.lock().expect("fake").push(e);
        self
    }

    /// Change the status (the user revoked or granted access in System Settings).
    pub fn set_status(&self, a: Access) {
        *self.status.lock().expect("fake") = a;
    }

    /// See no calendars (and so no events) while access stays `FullAccess`, as EventKit does
    /// when its store is not connected to the calendar daemon.
    pub fn set_blind(&self, blind: bool) {
        self.blind.store(blind, Ordering::SeqCst);
    }

    /// Be blind for the next `n` event reads only (a store that connects a moment later).
    pub fn set_blind_for(&self, n: usize) {
        self.blind_reads.store(n, Ordering::SeqCst);
    }

    /// Add an event (the user created one in Calendar.app); no notification is sent.
    pub fn push_event(&self, e: EkEvent) {
        self.events.lock().expect("fake").push(e);
    }

    /// Remove the events with `uid`.
    pub fn remove_event(&self, uid: &str) {
        self.events.lock().expect("fake").retain(|e| e.uid != uid);
    }

    /// Send a change notification to every watcher, as EventKit does after an edit.
    pub fn notify_changed(&self) {
        let ws: Vec<OnChange> = self.watchers.0.lock().expect("fake").clone();
        for w in ws {
            w();
        }
    }

    /// How many watchers are registered.
    pub fn watchers(&self) -> usize {
        self.watchers.0.lock().expect("fake").len()
    }

    fn visible(&self) -> Vec<EkCalendar> {
        if self.blind.load(Ordering::SeqCst) {
            Vec::new()
        } else {
            self.calendars.clone()
        }
    }

    /// How many times access was requested.
    pub fn requests(&self) -> usize {
        self.requests.load(Ordering::SeqCst)
    }

    /// How many event reads were made.
    pub fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }

    fn check(&self) -> Result<(), EventStoreError> {
        match self.status() {
            Access::FullAccess => Ok(()),
            a => Err(EventStoreError::PermissionDenied(a)),
        }
    }
}

impl EventStore for FakeEventStore {
    fn status(&self) -> Access {
        *self.status.lock().expect("fake")
    }

    fn request_access(&self) -> Result<Access, EventStoreError> {
        self.requests.fetch_add(1, Ordering::SeqCst);
        let mut s = self.status.lock().expect("fake");
        if *s == Access::NotDetermined {
            *s = self.answer;
        }
        Ok(*s)
    }

    fn calendars(&self) -> Result<Vec<EkCalendar>, EventStoreError> {
        self.check()?;
        Ok(self.visible())
    }

    fn events(
        &self,
        start: f64,
        end: f64,
        calendar_ids: &[String],
    ) -> Result<Vec<EkEvent>, EventStoreError> {
        self.check()?;
        self.reads.fetch_add(1, Ordering::SeqCst);
        let blind_now = loop {
            let n = self.blind_reads.load(Ordering::SeqCst);
            if n == 0 {
                break false;
            }
            if self
                .blind_reads
                .compare_exchange(n, n - 1, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
            {
                break true;
            }
        };
        let visible: Vec<String> = if blind_now {
            Vec::new()
        } else {
            self.visible().into_iter().map(|c| c.id).collect()
        };
        let chosen: Vec<String> = pick_calendars(&visible, calendar_ids)?
            .into_iter()
            .map(|i| visible[i].clone())
            .collect();
        Ok(self
            .events
            .lock()
            .expect("fake")
            .iter()
            .filter(|e| e.start < end && (e.end > start || e.end == e.start && e.start >= start))
            .filter(|e| chosen.contains(&e.calendar_id))
            .cloned()
            .collect())
    }

    fn watch(&self, on_change: OnChange) -> Result<(), EventStoreError> {
        self.watchers.0.lock().expect("fake").push(on_change);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mailto_addresses() {
        assert_eq!(
            mailto("mailto:Anna@Example.com").as_deref(),
            Some("anna@example.com")
        );
        assert_eq!(
            mailto("MAILTO:b@x.ru?subject=hi").as_deref(),
            Some("b@x.ru")
        );
        assert_eq!(mailto("urn:uuid:1"), None);
        assert_eq!(mailto("mailto:"), None);
    }

    #[test]
    fn unsupported_never_reads() {
        let s = Unsupported;
        assert!(!s.supported());
        assert_eq!(s.request_access(), Err(EventStoreError::Unsupported));
        assert_eq!(s.calendars(), Err(EventStoreError::Unsupported));
    }

    #[test]
    fn none_of_the_wanted_calendars_visible_is_an_error() {
        let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            pick_calendars(&v(&["a", "b"]), &v(&["b", "c"])),
            Ok(vec![1])
        );
        assert_eq!(pick_calendars(&v(&["a", "b"]), &[]), Ok(vec![0, 1]));
        assert_eq!(pick_calendars(&[], &[]), Ok(vec![]));
        assert!(matches!(
            pick_calendars(&[], &v(&["a"])),
            Err(EventStoreError::NoCalendarsVisible(_))
        ));
        assert!(matches!(
            pick_calendars(&v(&["x"]), &v(&["a"])),
            Err(EventStoreError::NoCalendarsVisible(_))
        ));
    }

    #[test]
    fn fake_asks_and_remembers() {
        let s = FakeEventStore::new(Access::NotDetermined, Access::FullAccess)
            .with_calendar("c1", "Home");
        assert!(matches!(
            s.calendars(),
            Err(EventStoreError::PermissionDenied(_))
        ));
        assert_eq!(s.request_access(), Ok(Access::FullAccess));
        assert_eq!(s.requests(), 1);
        assert_eq!(s.calendars().unwrap().len(), 1);
    }
}
