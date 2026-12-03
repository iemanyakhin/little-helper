//! iCalendar parsing and recurrence expansion on `calcard` (spec: calendar-read, "iCalendar
//! recurrence and time zones"; design §6). The only place that sees `chrono`: everything leaves
//! as `jiff` values.

use calcard::common::timezone::Tz;
use calcard::icalendar::dates::TimeOrDelta;
use calcard::icalendar::{
    ICalendar, ICalendarComponent, ICalendarComponentType, ICalendarParameterName,
    ICalendarParameterValue, ICalendarProperty, ICalendarStatus, ICalendarTransparency,
    ICalendarValue,
};
use calcard::{Entry, Parser};
use chrono::{DateTime, Datelike};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;

use crate::{Event, Range, Status, Transparency, When, add_days};

/// Most occurrences walked per calendar object (from DTSTART on, design §6).
pub const MAX_OCCURRENCES: usize = 20_000;

/// The zone `calcard` uses for floating times: the IANA zone of `zone`, else UTC.
fn default_tz(zone: &TimeZone) -> chrono_tz::Tz {
    zone.iana_name()
        .and_then(|n| n.parse::<chrono_tz::Tz>().ok())
        .unwrap_or(chrono_tz::UTC)
}

fn text(c: &ICalendarComponent, p: ICalendarProperty) -> Option<String> {
    c.property(&p)
        .and_then(|e| e.values.first())
        .and_then(|v| v.as_text())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// `ATTENDEE` lines: `CN` and the `mailto:` address (change add-people-v0).
fn attendees(c: &ICalendarComponent) -> Vec<crate::Attendee> {
    c.properties(&ICalendarProperty::Attendee)
        .filter_map(|e| {
            let email = e
                .values
                .first()
                .and_then(|v| v.as_text())
                .and_then(lh_platform::calendar::mailto);
            let name = e.params.iter().find_map(|p| match (&p.name, &p.value) {
                (ICalendarParameterName::Cn, ICalendarParameterValue::Text(t)) => {
                    Some(t.trim().to_string()).filter(|t| !t.is_empty())
                }
                _ => None,
            });
            (name.is_some() || email.is_some()).then_some(crate::Attendee { name, email })
        })
        .collect()
}

/// Whether DTSTART is a date without a time (an all-day event).
fn all_day(c: &ICalendarComponent) -> bool {
    match c
        .property(&ICalendarProperty::Dtstart)
        .and_then(|e| e.values.first())
    {
        Some(ICalendarValue::PartialDateTime(dt)) => !dt.has_time(),
        _ => false,
    }
}

fn dtstart_tzid(c: &ICalendarComponent) -> Option<String> {
    c.property(&ICalendarProperty::Dtstart)
        .and_then(|e| e.tz_id())
        .map(str::to_string)
}

fn timestamp(d: &DateTime<Tz>) -> Option<Timestamp> {
    Timestamp::new(d.timestamp(), d.timestamp_subsec_nanos() as i32).ok()
}

fn civil(d: &DateTime<Tz>) -> Option<Date> {
    let n = d.naive_local().date();
    Date::new(n.year() as i16, n.month() as i8, n.day() as i8).ok()
}

/// Parse `ics` (one or more VCALENDAR objects) and return the occurrences of its events that
/// overlap `range`, with floating times and all-day dates read in `zone`. Unreadable components
/// are skipped (and logged).
pub fn expand(ics: &str, calendar: &str, range: &Range, zone: &TimeZone) -> Vec<Event> {
    let mut out = Vec::new();
    let mut parser = Parser::new(ics);
    loop {
        match parser.entry() {
            Entry::ICalendar(cal) => expand_one(&cal, calendar, range, zone, &mut out),
            Entry::Eof => break,
            Entry::InvalidLine(l) => {
                tracing::debug!(
                    calendar,
                    "skipping an invalid iCalendar line ({} bytes)",
                    l.len()
                )
            }
            other => {
                tracing::warn!(calendar, "unreadable iCalendar object: {other:?}");
                break;
            }
        }
    }
    out
}

fn expand_one(
    cal: &ICalendar,
    calendar: &str,
    range: &Range,
    zone: &TimeZone,
    out: &mut Vec<Event>,
) {
    let exp = cal.expand_dates(default_tz(zone), MAX_OCCURRENCES);
    for e in &exp.errors {
        tracing::warn!(
            calendar,
            comp = e.comp_id,
            "skipping an unreadable event: {:?}",
            e.error
        );
    }
    for occ in exp.events {
        let Some(comp) = cal.components.get(occ.comp_id as usize) else {
            continue;
        };
        if comp.component_type != ICalendarComponentType::VEvent {
            continue;
        }
        let start = occ.start;
        let end = match occ.end {
            TimeOrDelta::Time(t) => t,
            TimeOrDelta::Delta(d) => start + d,
        };
        let when = if all_day(comp) {
            let (Some(s), Some(e)) = (civil(&start), civil(&end)) else {
                continue;
            };
            When::AllDay {
                start: s,
                end: if e > s { e } else { add_days(s, 1) },
            }
        } else {
            let (Some(s), Some(e)) = (timestamp(&start), timestamp(&end)) else {
                continue;
            };
            When::Timed {
                start: s,
                end: e.max(s),
            }
        };
        if !when.overlaps(range, zone) {
            continue;
        }
        let instance = match when {
            When::Timed { start, .. } => start.to_string(),
            When::AllDay { start, .. } => start.to_string(),
        };
        out.push(Event {
            calendar: calendar.to_string(),
            uid: comp.uid().unwrap_or_default().to_string(),
            instance,
            title: text(comp, ICalendarProperty::Summary).unwrap_or_default(),
            location: text(comp, ICalendarProperty::Location),
            when,
            tz: dtstart_tzid(comp),
            status: match comp.status() {
                Some(ICalendarStatus::Cancelled) => Status::Cancelled,
                Some(ICalendarStatus::Tentative) => Status::Tentative,
                _ => Status::Confirmed,
            },
            transparency: match comp.transparency() {
                Some(ICalendarTransparency::Transparent) => Some(Transparency::Free),
                Some(ICalendarTransparency::Opaque) => Some(Transparency::Busy),
                None => None,
            },
            recurring: comp.is_recurrent_or_override(),
            attendees: attendees(comp),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> Timestamp {
        s.parse().unwrap()
    }

    fn zone(n: &str) -> TimeZone {
        TimeZone::get(n).unwrap()
    }

    fn crlf(s: &str) -> String {
        s.lines().map(str::trim).collect::<Vec<_>>().join("\r\n") + "\r\n"
    }

    fn starts(v: &[Event]) -> Vec<String> {
        v.iter()
            .map(|e| match e.when {
                When::Timed { start, .. } => start.to_string(),
                When::AllDay { start, .. } => start.to_string(),
            })
            .collect()
    }

    #[test]
    fn weekly_series_with_an_exception_date() {
        let ics = crlf(
            "BEGIN:VCALENDAR
            VERSION:2.0
            BEGIN:VEVENT
            UID:standup@example.com
            DTSTART;TZID=Europe/Berlin:20261102T090000
            DTEND;TZID=Europe/Berlin:20261102T093000
            RRULE:FREQ=WEEKLY;BYDAY=MO
            EXDATE;TZID=Europe/Berlin:20261116T090000
            SUMMARY:Standup
            END:VEVENT
            END:VCALENDAR",
        );
        let z = zone("Europe/Berlin");
        let nov = Range::new(ts("2026-10-31T23:00:00Z"), ts("2026-11-30T23:00:00Z"));
        let v = expand(&ics, "c", &nov, &z);
        // 09:00 CET = 08:00 UTC; 30 Nov starts at 08:00 UTC, still inside (range ends 23:00 UTC).
        assert_eq!(
            starts(&v),
            [
                "2026-11-02T08:00:00Z",
                "2026-11-09T08:00:00Z",
                "2026-11-23T08:00:00Z",
                "2026-11-30T08:00:00Z"
            ]
        );
        assert!(v.iter().all(|e| e.recurring && e.title == "Standup"));
        assert_eq!(v[0].tz.as_deref(), Some("Europe/Berlin"));
        let When::Timed { start, end } = v[0].when else {
            panic!()
        };
        assert_eq!(end.as_second() - start.as_second(), 1800);
    }

    #[test]
    fn moved_occurrence() {
        let ics = crlf(
            "BEGIN:VCALENDAR
            VERSION:2.0
            BEGIN:VEVENT
            UID:daily@example.com
            DTSTART:20261201T100000Z
            DURATION:PT1H
            RRULE:FREQ=DAILY;COUNT=5
            SUMMARY:Daily
            END:VEVENT
            BEGIN:VEVENT
            UID:daily@example.com
            RECURRENCE-ID:20261203T100000Z
            DTSTART:20261203T150000Z
            DTEND:20261203T160000Z
            SUMMARY:Daily (moved)
            END:VEVENT
            END:VCALENDAR",
        );
        let r = Range::new(ts("2026-12-01T00:00:00Z"), ts("2026-12-10T00:00:00Z"));
        let mut v = expand(&ics, "c", &r, &TimeZone::UTC);
        v.sort_by_key(|e| e.when.bounds(&TimeZone::UTC).0);
        assert_eq!(
            starts(&v),
            [
                "2026-12-01T10:00:00Z",
                "2026-12-02T10:00:00Z",
                "2026-12-03T15:00:00Z",
                "2026-12-04T10:00:00Z",
                "2026-12-05T10:00:00Z"
            ]
        );
        assert_eq!(v[2].title, "Daily (moved)");
        assert_eq!(v[1].title, "Daily");
    }

    #[test]
    fn daylight_saving_change_keeps_wall_time() {
        let ics = crlf(
            "BEGIN:VCALENDAR
            VERSION:2.0
            BEGIN:VTIMEZONE
            TZID:Eastern Standard Time
            BEGIN:STANDARD
            DTSTART:19701101T020000
            RRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU
            TZOFFSETFROM:-0400
            TZOFFSETTO:-0500
            TZNAME:EST
            END:STANDARD
            BEGIN:DAYLIGHT
            DTSTART:19700308T020000
            RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU
            TZOFFSETFROM:-0500
            TZOFFSETTO:-0400
            TZNAME:EDT
            END:DAYLIGHT
            END:VTIMEZONE
            BEGIN:VEVENT
            UID:walk@example.com
            DTSTART;TZID=Eastern Standard Time:20261001T090000
            DTEND;TZID=Eastern Standard Time:20261001T100000
            RRULE:FREQ=DAILY
            SUMMARY:Walk
            END:VEVENT
            END:VCALENDAR",
        );
        let r = Range::new(ts("2026-10-31T00:00:00Z"), ts("2026-11-03T00:00:00Z"));
        let mut v = expand(&ics, "c", &r, &TimeZone::UTC);
        v.sort_by_key(|e| e.when.bounds(&TimeZone::UTC).0);
        assert_eq!(
            starts(&v),
            [
                "2026-10-31T13:00:00Z",
                "2026-11-01T14:00:00Z",
                "2026-11-02T14:00:00Z"
            ]
        );
    }

    #[test]
    fn iana_zone_keeps_wall_time() {
        let ics = crlf(
            "BEGIN:VCALENDAR
            BEGIN:VEVENT
            UID:ny@example.com
            DTSTART;TZID=America/New_York:20261030T090000
            DURATION:PT30M
            RRULE:FREQ=DAILY;COUNT=4
            SUMMARY:NY
            END:VEVENT
            END:VCALENDAR",
        );
        let r = Range::new(ts("2026-10-30T00:00:00Z"), ts("2026-11-03T00:00:00Z"));
        let mut v = expand(&ics, "c", &r, &zone("Europe/Moscow"));
        v.sort_by_key(|e| e.when.bounds(&TimeZone::UTC).0);
        assert_eq!(
            starts(&v),
            [
                "2026-10-30T13:00:00Z",
                "2026-10-31T13:00:00Z",
                "2026-11-01T14:00:00Z",
                "2026-11-02T14:00:00Z"
            ]
        );
    }

    #[test]
    fn all_day_and_floating_events() {
        let ics = crlf(
            "BEGIN:VCALENDAR
            BEGIN:VEVENT
            UID:a@example.com
            DTSTART;VALUE=DATE:20261203
            SUMMARY:Holiday
            END:VEVENT
            BEGIN:VEVENT
            UID:f@example.com
            DTSTART:20261203T120000
            DTEND:20261203T130000
            SUMMARY:Lunch
            END:VEVENT
            END:VCALENDAR",
        );
        let z = zone("Europe/Moscow");
        let day = Range::new(ts("2026-12-02T21:00:00Z"), ts("2026-12-03T21:00:00Z"));
        let v = expand(&ics, "c", &day, &z);
        assert_eq!(v.len(), 2, "{v:?}");
        let hol = v.iter().find(|e| e.title == "Holiday").unwrap();
        assert_eq!(
            hol.when,
            When::AllDay {
                start: jiff::civil::date(2026, 12, 3),
                end: jiff::civil::date(2026, 12, 4)
            }
        );
        let lunch = v.iter().find(|e| e.title == "Lunch").unwrap();
        assert_eq!(
            lunch
                .when
                .bounds(&z)
                .0
                .to_zoned_datetime(z.clone())
                .to_string(),
            "2026-12-03T12:00:00+03:00[Europe/Moscow]"
        );
    }

    /// calendar-read "Attendees" (add-people-v0).
    #[test]
    fn attendees_with_names_and_emails() {
        let ics = crlf(
            "BEGIN:VCALENDAR
            BEGIN:VEVENT
            UID:meet@example.com
            DTSTART:20261203T100000Z
            DTEND:20261203T110000Z
            SUMMARY:Встреча
            ATTENDEE;CN=Анна Котова;ROLE=REQ-PARTICIPANT:mailto:Anna@Example.com
            ATTENDEE:MAILTO:bob@example.com
            ATTENDEE;CN=Room 5:urn:uuid:42
            END:VEVENT
            END:VCALENDAR",
        );
        let r = Range::new(ts("2026-12-03T00:00:00Z"), ts("2026-12-04T00:00:00Z"));
        let v = expand(&ics, "c", &r, &TimeZone::UTC);
        let a: Vec<(Option<&str>, Option<&str>)> = v[0]
            .attendees
            .iter()
            .map(|a| (a.name.as_deref(), a.email.as_deref()))
            .collect();
        assert_eq!(
            a,
            [
                (Some("Анна Котова"), Some("anna@example.com")),
                (None, Some("bob@example.com")),
                (Some("Room 5"), None),
            ]
        );
    }

    #[test]
    fn broken_component_skipped() {
        let ics = crlf(
            "BEGIN:VCALENDAR
            BEGIN:VEVENT
            UID:broken@example.com
            SUMMARY:No start
            END:VEVENT
            BEGIN:VEVENT
            UID:ok@example.com
            DTSTART:20261203T100000Z
            DTEND:20261203T110000Z
            SUMMARY:Fine
            END:VEVENT
            END:VCALENDAR",
        );
        let r = Range::new(ts("2026-12-03T00:00:00Z"), ts("2026-12-04T00:00:00Z"));
        let v = expand(&ics, "c", &r, &TimeZone::UTC);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].title, "Fine");
        assert_eq!(v[0].uid, "ok@example.com");
    }

    #[test]
    fn rdate_count_until_and_status() {
        let ics = crlf(
            "BEGIN:VCALENDAR
            BEGIN:VEVENT
            UID:u@example.com
            DTSTART:20261201T080000Z
            DTEND:20261201T090000Z
            RRULE:FREQ=WEEKLY;INTERVAL=2;UNTIL=20261231T235959Z
            RDATE:20261205T080000Z
            STATUS:TENTATIVE
            TRANSP:TRANSPARENT
            SUMMARY:Biweekly
            LOCATION:Room 1
            END:VEVENT
            END:VCALENDAR",
        );
        let r = Range::new(ts("2026-12-01T00:00:00Z"), ts("2027-01-31T00:00:00Z"));
        let mut v = expand(&ics, "c", &r, &TimeZone::UTC);
        v.sort_by_key(|e| e.when.bounds(&TimeZone::UTC).0);
        assert_eq!(
            starts(&v),
            [
                "2026-12-01T08:00:00Z",
                "2026-12-05T08:00:00Z",
                "2026-12-15T08:00:00Z",
                "2026-12-29T08:00:00Z"
            ]
        );
        assert_eq!(v[0].status, Status::Tentative);
        assert_eq!(v[0].transparency, Some(Transparency::Free));
        assert_eq!(v[0].location.as_deref(), Some("Room 1"));
    }

    #[test]
    fn old_infinite_series_reaches_today() {
        let ics = crlf(
            "BEGIN:VCALENDAR
            BEGIN:VEVENT
            UID:old@example.com
            DTSTART:20150105T070000Z
            DURATION:PT15M
            RRULE:FREQ=DAILY
            SUMMARY:Old daily
            END:VEVENT
            END:VCALENDAR",
        );
        let r = Range::new(ts("2026-12-02T00:00:00Z"), ts("2026-12-03T00:00:00Z"));
        let v = expand(&ics, "c", &r, &TimeZone::UTC);
        assert_eq!(starts(&v), ["2026-12-02T07:00:00Z"]);
    }
}
