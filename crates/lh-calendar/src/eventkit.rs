//! [`CalendarSource`] over the system store (EventKit on macOS; design §4). Reads never ask for
//! access: without full access they fail with `PermissionDenied`.

use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use lh_platform::calendar::{EkAvailability, EkEvent, EkStatus, EventStore, EventStoreError};

use crate::{CalendarInfo, CalendarSource, Event, Range, SourceError, Status, Transparency, When};

/// Wait before the one retry of a read whose store saw no calendars (calendar-read, "EventKit
/// store that sees no calendars").
pub const BLIND_RETRY: Duration = Duration::from_secs(2);

pub struct EventKitSource {
    store: Arc<dyn EventStore>,
    blind_retry: Duration,
}

impl EventKitSource {
    pub fn new(store: Arc<dyn EventStore>) -> EventKitSource {
        EventKitSource {
            store,
            blind_retry: BLIND_RETRY,
        }
    }

    /// Another wait before the blind-store retry (tests).
    pub fn with_blind_retry(mut self, wait: Duration) -> EventKitSource {
        self.blind_retry = wait;
        self
    }
}

pub fn map_error(e: EventStoreError) -> SourceError {
    match e {
        EventStoreError::Unsupported => SourceError::Unsupported(e.to_string()),
        EventStoreError::PermissionDenied(_) => SourceError::PermissionDenied(e.to_string()),
        EventStoreError::Timeout
        | EventStoreError::NoCalendarsVisible(_)
        | EventStoreError::Other(_) => SourceError::Unavailable(e.to_string()),
    }
}

fn ts(secs: f64) -> Timestamp {
    Timestamp::from_millisecond((secs * 1000.0).round() as i64).unwrap_or(Timestamp::UNIX_EPOCH)
}

/// One EventKit occurrence as an [`Event`]; all-day dates are the local dates in `zone`.
pub fn convert(e: EkEvent, zone: &TimeZone) -> Event {
    let (start, end) = (ts(e.start), ts(e.end));
    let when = if e.all_day {
        let s = start.to_zoned_datetime(zone.clone()).date();
        // EventKit ends all-day events at 23:59:59 of the last day.
        let last = ts(e.end - 1.0)
            .to_zoned_datetime(zone.clone())
            .date()
            .max(s);
        When::AllDay {
            start: s,
            end: crate::add_days(last, 1),
        }
    } else {
        When::Timed {
            start,
            end: end.max(start),
        }
    };
    let instance = match when {
        When::Timed { start, .. } => start.to_string(),
        When::AllDay { start, .. } => start.to_string(),
    };
    Event {
        calendar: e.calendar_id,
        uid: e.uid,
        instance,
        title: e.title,
        location: e.location,
        when,
        tz: e.tz,
        status: match e.status {
            EkStatus::Cancelled => Status::Cancelled,
            EkStatus::Tentative => Status::Tentative,
            EkStatus::None | EkStatus::Confirmed => Status::Confirmed,
        },
        transparency: match e.availability {
            EkAvailability::Free => Some(Transparency::Free),
            EkAvailability::Busy | EkAvailability::Unavailable | EkAvailability::Tentative => {
                // EventKit reports `busy` for every event of calendars that support
                // availability; for all-day events that is the default, not a choice.
                if e.all_day && e.availability == EkAvailability::Busy {
                    None
                } else {
                    Some(Transparency::Busy)
                }
            }
            EkAvailability::NotSupported => None,
        },
        recurring: e.recurring,
        attendees: e
            .attendees
            .into_iter()
            .map(|a| crate::Attendee {
                name: a.name,
                email: a.email,
            })
            .collect(),
    }
}

impl CalendarSource for EventKitSource {
    fn kind(&self) -> &'static str {
        "eventkit"
    }

    fn calendars(&self) -> BoxFuture<'_, Result<Vec<CalendarInfo>, SourceError>> {
        let store = self.store.clone();
        Box::pin(async move {
            let cals = tokio::task::spawn_blocking(move || store.calendars())
                .await
                .map_err(|e| SourceError::Unavailable(e.to_string()))?
                .map_err(map_error)?;
            Ok(cals
                .into_iter()
                .map(|c| CalendarInfo {
                    source_id: c.id,
                    name: match c.source {
                        Some(s) if !s.is_empty() => format!("{} ({s})", c.title),
                        _ => c.title,
                    },
                    color: None,
                })
                .collect())
        })
    }

    fn events<'a>(
        &'a self,
        calendars: &'a [String],
        range: Range,
        zone: &'a TimeZone,
    ) -> BoxFuture<'a, Result<Vec<Event>, SourceError>> {
        let store = self.store.clone();
        let ids = calendars.to_vec();
        Box::pin(async move {
            let start = range.start.as_millisecond() as f64 / 1000.0;
            let end = range.end.as_millisecond() as f64 / 1000.0;
            let read = |store: Arc<dyn EventStore>, ids: Vec<String>| async move {
                tokio::task::spawn_blocking(move || store.events(start, end, &ids))
                    .await
                    .map_err(|e| EventStoreError::Other(e.to_string()))?
            };
            // A store not yet connected to the calendar daemon sees no calendars: one retry
            // a moment later (the real store makes a new EKEventStore for every read).
            let raw = match read(store.clone(), ids.clone()).await {
                Err(EventStoreError::NoCalendarsVisible(why)) => {
                    tracing::info!("calendar: {why}; retrying in {:?}", self.blind_retry);
                    tokio::time::sleep(self.blind_retry).await;
                    read(store, ids).await
                }
                r => r,
            }
            .map_err(map_error)?;
            Ok(raw
                .into_iter()
                .map(|e| convert(e, zone))
                .filter(|e| e.when.overlaps(&range, zone))
                .collect())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lh_platform::calendar::{Access, FakeEventStore};

    fn ev(title: &str, start: &str, end: &str, all_day: bool) -> EkEvent {
        let s: Timestamp = start.parse().unwrap();
        let e: Timestamp = end.parse().unwrap();
        EkEvent {
            calendar_id: "home".into(),
            uid: format!("{title}@icloud"),
            title: title.into(),
            location: None,
            start: s.as_second() as f64,
            end: e.as_second() as f64,
            all_day,
            tz: Some("Europe/Moscow".into()),
            status: EkStatus::Confirmed,
            availability: EkAvailability::Busy,
            recurring: false,
            attendees: Vec::new(),
        }
    }

    fn day() -> Range {
        Range::new(
            "2026-12-01T21:00:00Z".parse().unwrap(),
            "2026-12-02T21:00:00Z".parse().unwrap(),
        )
    }

    /// calendar-read "Blind store recovers on the retry" (source part).
    #[tokio::test]
    async fn blind_store_recovers_on_the_retry() {
        let zone = TimeZone::get("Europe/Moscow").unwrap();
        let store = Arc::new(
            FakeEventStore::new(Access::FullAccess, Access::FullAccess)
                .with_calendar("home", "Home")
                .with_event(ev(
                    "Стоматолог",
                    "2026-12-02T07:00:00Z",
                    "2026-12-02T08:00:00Z",
                    false,
                )),
        );
        let src = EventKitSource::new(store.clone()).with_blind_retry(Duration::from_millis(10));
        let ids = vec!["home".to_string()];
        store.set_blind_for(1);
        let v = src.events(&ids, day(), &zone).await.unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(store.reads(), 2);
        // blind twice: reported, never an empty day
        store.set_blind_for(2);
        let e = src.events(&ids, day(), &zone).await.unwrap_err();
        assert!(matches!(e, SourceError::Unavailable(_)), "{e:?}");
        assert_eq!(store.reads(), 4);
    }

    #[tokio::test]
    async fn occurrences_from_a_source() {
        let zone = TimeZone::get("Europe/Moscow").unwrap();
        let store = FakeEventStore::new(Access::FullAccess, Access::FullAccess)
            .with_calendar("home", "Home")
            .with_event(ev(
                "Стоматолог",
                "2026-12-02T07:00:00Z",
                "2026-12-02T08:00:00Z",
                false,
            ))
            .with_event(ev(
                "Other day",
                "2026-12-05T07:00:00Z",
                "2026-12-05T08:00:00Z",
                false,
            ));
        let src = EventKitSource::new(Arc::new(store));
        let v = src.events(&[], day(), &zone).await.unwrap();
        assert_eq!(v.len(), 1);
        let (s, e) = v[0].when.bounds(&zone);
        assert_eq!(
            s.to_zoned_datetime(zone.clone()).to_string(),
            "2026-12-02T10:00:00+03:00[Europe/Moscow]"
        );
        assert_eq!(
            e.to_zoned_datetime(zone.clone()).to_string(),
            "2026-12-02T11:00:00+03:00[Europe/Moscow]"
        );
        assert_eq!(v[0].title, "Стоматолог");
        assert_eq!(v[0].calendar, "home");
        let cals = src.calendars().await.unwrap();
        assert_eq!(cals[0].name, "Home (iCloud)");
    }

    #[tokio::test]
    async fn reading_never_asks() {
        let zone = TimeZone::UTC;
        let store = Arc::new(FakeEventStore::new(Access::Denied, Access::FullAccess));
        let src = EventKitSource::new(store.clone());
        let e = src.events(&[], day(), &zone).await.unwrap_err();
        assert_eq!(e.code(), "permission_denied");
        let e = src.calendars().await.unwrap_err();
        assert_eq!(e.code(), "permission_denied");
        assert_eq!(store.requests(), 0);
    }

    #[test]
    fn all_day_event_dates() {
        let zone = TimeZone::get("Europe/Moscow").unwrap();
        // EventKit: 3 Dec 00:00 to 3 Dec 23:59:59 local.
        let e = ev(
            "Holiday",
            "2026-12-02T21:00:00Z",
            "2026-12-03T20:59:59Z",
            true,
        );
        let c = convert(e, &zone);
        assert_eq!(
            c.when,
            When::AllDay {
                start: jiff::civil::date(2026, 12, 3),
                end: jiff::civil::date(2026, 12, 4)
            }
        );
        assert!(!c.busy());
    }
}
