//! Reading calendars (spec: calendar-read; add-calendar-read design §2, §3, §8).
//!
//! A [`CalendarSource`] lists calendars and returns the occurrences of events in a time range,
//! already expanded. There is no write operation. Sources: [`caldav::CalDav`] (any OS) and
//! [`eventkit::EventKitSource`] (macOS, over [`lh_platform::calendar::EventStore`]). Times are
//! `jiff` values; floating times and all-day dates are read in the zone the caller gives.

pub mod caldav;
pub mod eventkit;
pub mod fake;
pub mod ical;

use futures::future::BoxFuture;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Span, Timestamp};

/// A calendar of a source. `source_id` is the source's own id (a CalDAV collection URL, an
/// EventKit calendar identifier).
#[derive(Debug, Clone, PartialEq)]
pub struct CalendarInfo {
    pub source_id: String,
    pub name: String,
    pub color: Option<String>,
}

/// When an occurrence happens. Ends are exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Timed { start: Timestamp, end: Timestamp },
    AllDay { start: Date, end: Date },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Confirmed,
    Tentative,
    Cancelled,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Confirmed => "confirmed",
            Status::Tentative => "tentative",
            Status::Cancelled => "cancelled",
        }
    }

    pub fn parse(s: &str) -> Status {
        match s {
            "tentative" => Status::Tentative,
            "cancelled" => Status::Cancelled,
            _ => Status::Confirmed,
        }
    }
}

/// Whether an occurrence blocks time, when the source says so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transparency {
    Busy,
    Free,
}

impl Transparency {
    pub fn as_str(self) -> &'static str {
        match self {
            Transparency::Busy => "busy",
            Transparency::Free => "free",
        }
    }

    pub fn parse(s: &str) -> Option<Transparency> {
        match s {
            "busy" => Some(Transparency::Busy),
            "free" => Some(Transparency::Free),
            _ => None,
        }
    }
}

/// One occurrence.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    /// `source_id` of the calendar.
    pub calendar: String,
    pub uid: String,
    /// The occurrence within its series: the start in UTC (RFC 3339) or the date.
    pub instance: String,
    pub title: String,
    pub location: Option<String>,
    pub when: When,
    /// IANA zone the event was written in, when known.
    pub tz: Option<String>,
    pub status: Status,
    pub transparency: Option<Transparency>,
    pub recurring: bool,
    /// Invited people (iCalendar `ATTENDEE`, EventKit `EKParticipant`), the user excluded
    /// where the source says so (change add-people-v0).
    pub attendees: Vec<Attendee>,
}

/// One attendee: display name (`CN`) and lowercase email (`mailto:`), either may be missing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Attendee {
    pub name: Option<String>,
    pub email: Option<String>,
}

/// `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Range {
    pub start: Timestamp,
    pub end: Timestamp,
}

impl Range {
    pub fn new(start: Timestamp, end: Timestamp) -> Range {
        Range { start, end }
    }
}

/// Start of a civil date in a zone.
pub fn day_start(d: Date, zone: &TimeZone) -> Timestamp {
    d.to_zoned_datetime(zone.clone())
        .map(|z| z.timestamp())
        .unwrap_or_else(|_| Timestamp::UNIX_EPOCH)
}

impl When {
    /// Instants of the occurrence; all-day dates are taken in `zone`.
    pub fn bounds(&self, zone: &TimeZone) -> (Timestamp, Timestamp) {
        match *self {
            When::Timed { start, end } => (start, end),
            When::AllDay { start, end } => (day_start(start, zone), day_start(end, zone)),
        }
    }

    /// Whether the occurrence overlaps `r`. An occurrence without duration overlaps when it
    /// starts inside `r`.
    pub fn overlaps(&self, r: &Range, zone: &TimeZone) -> bool {
        let (s, e) = self.bounds(zone);
        if s == e {
            return s >= r.start && s < r.end;
        }
        s < r.end && e > r.start
    }
}

impl Event {
    /// Whether the occurrence blocks time (design §8): not cancelled, not marked free, and an
    /// all-day event only when explicitly busy.
    pub fn busy(&self) -> bool {
        if self.status == Status::Cancelled {
            return false;
        }
        match (self.transparency, self.when) {
            (Some(Transparency::Free), _) => false,
            (Some(Transparency::Busy), _) => true,
            (None, When::AllDay { .. }) => false,
            (None, When::Timed { .. }) => true,
        }
    }
}

/// Busy intervals in `range`: busy occurrences clipped to the range, sorted and merged
/// (touching intervals join).
pub fn free_busy(events: &[Event], range: &Range, zone: &TimeZone) -> Vec<Range> {
    let mut iv: Vec<Range> = events
        .iter()
        .filter(|e| e.busy())
        .map(|e| e.when.bounds(zone))
        .map(|(s, e)| Range::new(s.max(range.start), e.min(range.end)))
        .filter(|r| r.start < r.end)
        .collect();
    iv.sort_by_key(|r| (r.start, r.end));
    let mut out: Vec<Range> = Vec::new();
    for r in iv {
        match out.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

/// Sort for display: by day in `zone`, all-day first, then by start, then title.
pub fn sort_events(events: &mut [Event], zone: &TimeZone) {
    events.sort_by_key(|e| {
        let (s, _) = e.when.bounds(zone);
        let day = s.to_zoned_datetime(zone.clone()).date();
        let timed = matches!(e.when, When::Timed { .. });
        (day, timed, s, e.title.clone())
    });
}

/// Why a source failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SourceError {
    /// The server rejected the credentials.
    #[error("the calendar server rejected the user name or password: {0}")]
    Auth(String),
    /// No permission to read the system calendars.
    #[error("{0}")]
    PermissionDenied(String),
    /// The source does not exist on this system.
    #[error("{0}")]
    Unsupported(String),
    /// Network, server or system errors.
    #[error("{0}")]
    Unavailable(String),
    /// Bad input (URL, range).
    #[error("{0}")]
    Invalid(String),
}

impl SourceError {
    /// API error code (design §9).
    pub fn code(&self) -> &'static str {
        match self {
            SourceError::Auth(_) => "auth_failed",
            SourceError::PermissionDenied(_) => "permission_denied",
            SourceError::Unsupported(_) => "unsupported",
            SourceError::Unavailable(_) => "unavailable",
            SourceError::Invalid(_) => "invalid_request",
        }
    }
}

/// What tells whether a calendar changed (calendar-read, "CalDAV change polling"): an RFC 6578
/// `sync-token` or a CalendarServer `getctag`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ChangeToken {
    Sync(String),
    Ctag(String),
}

/// One calendar's answer to [`CalendarSource::check_changes`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeCheck {
    pub source_id: String,
    /// Changed since the known token (always `true` without one).
    pub changed: bool,
    /// The token to pass next time; `None` when the source has none.
    pub token: Option<ChangeToken>,
}

/// A read-only calendar source.
pub trait CalendarSource: Send + Sync {
    /// `eventkit` or `caldav`.
    fn kind(&self) -> &'static str;

    /// The source's event calendars.
    fn calendars(&self) -> BoxFuture<'_, Result<Vec<CalendarInfo>, SourceError>>;

    /// Occurrences overlapping `range` in the given calendars (`source_id`s; all when empty).
    /// Floating times and all-day dates are read in `zone`.
    fn events<'a>(
        &'a self,
        calendars: &'a [String],
        range: Range,
        zone: &'a TimeZone,
    ) -> BoxFuture<'a, Result<Vec<Event>, SourceError>>;

    /// Which of `calendars` (`source_id` with the token known from the last check) changed.
    /// The default, for sources without change tokens, says every calendar changed.
    fn check_changes<'a>(
        &'a self,
        calendars: &'a [(String, Option<ChangeToken>)],
    ) -> BoxFuture<'a, Result<Vec<ChangeCheck>, SourceError>> {
        Box::pin(async move {
            Ok(calendars
                .iter()
                .map(|(id, _)| ChangeCheck {
                    source_id: id.clone(),
                    changed: true,
                    token: None,
                })
                .collect())
        })
    }
}

/// `d` plus `days` days (saturating at the calendar bounds).
pub fn add_days(d: Date, days: i64) -> Date {
    d.checked_add(Span::new().days(days)).unwrap_or(d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    fn timed(title: &str, s: &str, e: &str) -> Event {
        Event {
            calendar: "c".into(),
            uid: title.into(),
            instance: s.into(),
            title: title.into(),
            location: None,
            when: When::Timed {
                start: ts(s),
                end: ts(e),
            },
            tz: None,
            status: Status::Confirmed,
            transparency: None,
            recurring: false,
            attendees: Vec::new(),
        }
    }

    #[test]
    fn merged_busy_time() {
        let zone = TimeZone::get("Europe/Moscow").unwrap();
        let mut free = timed("free", "2026-12-02T10:00:00Z", "2026-12-02T11:00:00Z");
        free.transparency = Some(Transparency::Free);
        let mut cancelled = timed("x", "2026-12-02T12:00:00Z", "2026-12-02T13:00:00Z");
        cancelled.status = Status::Cancelled;
        let mut all_day = timed("bday", "2026-12-02T00:00:00Z", "2026-12-02T00:00:00Z");
        all_day.when = When::AllDay {
            start: jiff::civil::date(2026, 12, 2),
            end: jiff::civil::date(2026, 12, 3),
        };
        let events = vec![
            timed("a", "2026-12-02T07:00:00Z", "2026-12-02T08:00:00Z"),
            timed("b", "2026-12-02T07:30:00Z", "2026-12-02T09:00:00Z"),
            free,
            cancelled,
            all_day,
        ];
        let day = Range::new(ts("2026-12-01T21:00:00Z"), ts("2026-12-02T21:00:00Z"));
        let busy = free_busy(&events, &day, &zone);
        assert_eq!(
            busy,
            vec![Range::new(
                ts("2026-12-02T07:00:00Z"),
                ts("2026-12-02T09:00:00Z")
            )]
        );
    }

    #[test]
    fn busy_clipped_and_touching_joined() {
        let zone = TimeZone::UTC;
        let events = vec![
            timed("a", "2026-12-01T23:00:00Z", "2026-12-02T01:00:00Z"),
            timed("b", "2026-12-02T01:00:00Z", "2026-12-02T02:00:00Z"),
        ];
        let day = Range::new(ts("2026-12-02T00:00:00Z"), ts("2026-12-03T00:00:00Z"));
        assert_eq!(
            free_busy(&events, &day, &zone),
            vec![Range::new(
                ts("2026-12-02T00:00:00Z"),
                ts("2026-12-02T02:00:00Z")
            )]
        );
    }

    #[test]
    fn all_day_sorted_first() {
        let zone = TimeZone::UTC;
        let mut all_day = timed("bday", "2026-12-02T00:00:00Z", "2026-12-02T00:00:00Z");
        all_day.when = When::AllDay {
            start: jiff::civil::date(2026, 12, 2),
            end: jiff::civil::date(2026, 12, 3),
        };
        let mut v = vec![
            timed("late", "2026-12-02T15:00:00Z", "2026-12-02T16:00:00Z"),
            timed("early", "2026-12-02T08:00:00Z", "2026-12-02T09:00:00Z"),
            all_day,
        ];
        sort_events(&mut v, &zone);
        let titles: Vec<&str> = v.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, ["bday", "early", "late"]);
    }
}
