//! EventKit through `objc2-event-kit` (add-calendar-read design §4).
//!
//! The only file in the workspace allowed to use `unsafe`: every EventKit binding is an
//! `unsafe fn`. Each block calls documented EventKit methods with arguments of the declared types
//! on objects we own (`Retained`), so the generated signatures hold. Nothing here runs in tests;
//! [`super::FakeEventStore`] stands in for it.
#![allow(unsafe_code)]

use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2_event_kit::EKEventStoreChangedNotification;
use objc2_event_kit::{
    EKAuthorizationStatus, EKCalendar, EKEntityType, EKEventAvailability, EKEventStatus,
    EKEventStore,
};
use objc2_foundation::{
    NSArray, NSDate, NSDefaultRunLoopMode, NSError, NSNotification, NSNotificationCenter, NSRunLoop,
};

use super::{
    Access, EkAttendee, EkAvailability, EkCalendar, EkEvent, EkStatus, EventStore, EventStoreError,
    OnChange,
};

/// How long `request_access` waits for the user to answer the dialog.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);

pub struct EventKit;

impl EventKit {
    pub fn new() -> EventKit {
        EventKit
    }

    fn store() -> Retained<EKEventStore> {
        // SAFETY: `new` returns a fresh, retained event store; it has no preconditions.
        unsafe { EKEventStore::new() }
    }

    fn require_full(&self) -> Result<Retained<EKEventStore>, EventStoreError> {
        match self.status() {
            Access::FullAccess => Ok(Self::store()),
            a => Err(EventStoreError::PermissionDenied(a)),
        }
    }

    fn event_calendars(store: &EKEventStore) -> Retained<NSArray<EKCalendar>> {
        // SAFETY: plain getter on a live store with a valid entity type.
        unsafe { store.calendarsForEntityType(EKEntityType::Event) }
    }
}

/// The observer thread (see [`EventStore::watch`]): a long-lived store, an observer of
/// `EKEventStoreChangedNotification` for it, and the thread's run loop serving whatever EventKit
/// schedules there. Never returns.
fn observe(on_change: OnChange, ready: mpsc::Sender<()>) {
    let store = EventKit::store();
    let center = NSNotificationCenter::defaultCenter();
    let block = RcBlock::new(move |_n: NonNull<NSNotification>| on_change());
    // SAFETY: the name is EventKit's notification name constant; the object is the live store
    // this thread keeps for its whole life; no queue means the block runs on the posting thread,
    // and it only calls a `Send + Sync` callback. The center copies the block.
    let _token = unsafe {
        center.addObserverForName_object_queue_usingBlock(
            Some(EKEventStoreChangedNotification),
            Some(&store),
            None,
            &block,
        )
    };
    let _ = ready.send(());
    let run_loop = NSRunLoop::currentRunLoop();
    loop {
        let until = NSDate::dateWithTimeIntervalSinceNow(60.0);
        // SAFETY: reading Foundation's run loop mode constant.
        let mode = unsafe { NSDefaultRunLoopMode };
        // `false` when the run loop has no sources (nothing to serve): wait instead of spinning.
        if !run_loop.runMode_beforeDate(mode, &until) {
            std::thread::sleep(Duration::from_secs(2));
        }
    }
}

/// Serve the main thread's run loop forever (see [`super::run_with_main_run_loop`]). On the
/// main thread the default mode is never empty (the main dispatch queue belongs to it), so
/// `runMode` waits for work instead of returning at once; the sleep only guards against a
/// run loop that has nothing to serve.
pub fn serve_main_run_loop() -> ! {
    let run_loop = NSRunLoop::mainRunLoop();
    loop {
        let until = NSDate::dateWithTimeIntervalSinceNow(60.0);
        // SAFETY: reading Foundation's run loop mode constant.
        let mode = unsafe { NSDefaultRunLoopMode };
        if !run_loop.runMode_beforeDate(mode, &until) {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
}

fn access(s: EKAuthorizationStatus) -> Access {
    match s {
        EKAuthorizationStatus::NotDetermined => Access::NotDetermined,
        EKAuthorizationStatus::Restricted => Access::Restricted,
        EKAuthorizationStatus::Denied => Access::Denied,
        EKAuthorizationStatus::FullAccess => Access::FullAccess,
        EKAuthorizationStatus::WriteOnly => Access::WriteOnly,
        _ => Access::Restricted,
    }
}

fn calendar(c: &EKCalendar) -> EkCalendar {
    // SAFETY: getters on a calendar object returned by the store.
    unsafe {
        EkCalendar {
            id: c.calendarIdentifier().to_string(),
            title: c.title().to_string(),
            source: c.source().map(|s| s.title().to_string()),
        }
    }
}

impl EventStore for EventKit {
    fn status(&self) -> Access {
        // SAFETY: class method without side effects; it never shows a dialog.
        access(unsafe { EKEventStore::authorizationStatusForEntityType(EKEntityType::Event) })
    }

    fn request_access(&self) -> Result<Access, EventStoreError> {
        let current = self.status();
        if current != Access::NotDetermined {
            return Ok(current);
        }
        let store = Self::store();
        let (tx, rx) = mpsc::channel::<bool>();
        let handler = RcBlock::new(move |granted: Bool, _err: *mut NSError| {
            let _ = tx.send(granted.as_bool());
        });
        // SAFETY: the handler matches `EKEventStoreRequestAccessCompletionHandler`
        // (`void (^)(BOOL, NSError *)`); EventKit copies the block, and `handler` stays alive
        // until this function returns. The store stays alive for the same time.
        unsafe { store.requestFullAccessToEventsWithCompletion(RcBlock::as_ptr(&handler)) };
        match rx.recv_timeout(REQUEST_TIMEOUT) {
            Ok(_) => Ok(self.status()),
            Err(_) => Err(EventStoreError::Timeout),
        }
    }

    fn calendars(&self) -> Result<Vec<EkCalendar>, EventStoreError> {
        let store = self.require_full()?;
        Ok(Self::event_calendars(&store)
            .iter()
            .map(|c| calendar(&c))
            .collect())
    }

    fn events(
        &self,
        start: f64,
        end: f64,
        calendar_ids: &[String],
    ) -> Result<Vec<EkEvent>, EventStoreError> {
        let store = self.require_full()?;
        let all: Vec<Retained<EKCalendar>> = Self::event_calendars(&store).iter().collect();
        let ids: Vec<String> = all.iter().map(|c| calendar(c).id).collect();
        // None of the wanted calendars visible is an error, not an empty day (see
        // `pick_calendars`).
        let chosen: Vec<Retained<EKCalendar>> = super::pick_calendars(&ids, calendar_ids)?
            .into_iter()
            .map(|i| all[i].clone())
            .collect();
        if chosen.is_empty() {
            return Ok(Vec::new());
        }
        let cals = NSArray::from_retained_slice(&chosen);
        let from = NSDate::dateWithTimeIntervalSince1970(start);
        let to = NSDate::dateWithTimeIntervalSince1970(end);
        // SAFETY: the predicate and the query take live objects of the declared types; EventKit
        // limits the span to four years, the daemon asks for at most 92 days.
        let found = unsafe {
            let p =
                store.predicateForEventsWithStartDate_endDate_calendars(&from, &to, Some(&cals));
            store.eventsMatchingPredicate(&p)
        };
        let mut out = Vec::with_capacity(found.len());
        for e in found.iter() {
            // SAFETY: getters on event objects returned by the store.
            let ev = unsafe {
                let uid = e
                    .calendarItemExternalIdentifier()
                    .or_else(|| e.eventIdentifier())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| e.calendarItemIdentifier().to_string());
                EkEvent {
                    calendar_id: e
                        .calendar()
                        .map(|c| c.calendarIdentifier().to_string())
                        .unwrap_or_default(),
                    uid,
                    title: e.title().to_string(),
                    location: e
                        .location()
                        .map(|s| s.to_string())
                        .filter(|s| !s.is_empty()),
                    start: e.startDate().timeIntervalSince1970(),
                    end: e.endDate().timeIntervalSince1970(),
                    all_day: e.isAllDay(),
                    tz: e.timeZone().map(|z| z.name().to_string()),
                    status: match e.status() {
                        EKEventStatus::Confirmed => EkStatus::Confirmed,
                        EKEventStatus::Tentative => EkStatus::Tentative,
                        EKEventStatus::Canceled => EkStatus::Cancelled,
                        _ => EkStatus::None,
                    },
                    availability: match e.availability() {
                        EKEventAvailability::Busy => EkAvailability::Busy,
                        EKEventAvailability::Free => EkAvailability::Free,
                        EKEventAvailability::Tentative => EkAvailability::Tentative,
                        EKEventAvailability::Unavailable => EkAvailability::Unavailable,
                        _ => EkAvailability::NotSupported,
                    },
                    recurring: e.hasRecurrenceRules(),
                    attendees: e
                        .attendees()
                        .map(|a| {
                            a.iter()
                                .filter(|p| !p.isCurrentUser())
                                .map(|p| EkAttendee {
                                    name: p
                                        .name()
                                        .map(|n| n.to_string())
                                        .filter(|n| !n.trim().is_empty()),
                                    email: p
                                        .URL()
                                        .absoluteString()
                                        .and_then(|u| super::mailto(&u.to_string())),
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                }
            };
            out.push(ev);
        }
        Ok(out)
    }

    fn watch(&self, on_change: OnChange) -> Result<(), EventStoreError> {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new()
            .name("eventkit-changes".into())
            .spawn(move || observe(on_change, tx))
            .map_err(|e| {
                EventStoreError::Other(format!("cannot start the EventKit observer: {e}"))
            })?;
        rx.recv_timeout(Duration::from_secs(10))
            .map_err(|_| EventStoreError::Other("the EventKit observer did not start".into()))
    }
}
