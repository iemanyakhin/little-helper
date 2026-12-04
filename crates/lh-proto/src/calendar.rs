//! Calendar wire types (spec: calendar-read, "Calendar API"; add-calendar-read design §9).
//!
//! Timed events carry RFC 3339 times with the user's offset; all-day events carry dates
//! (`YYYY-MM-DD`) with an inclusive last day.

use serde::{Deserialize, Serialize};

/// A connected calendar account. Secrets are never part of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarAccount {
    pub id: String,
    /// `eventkit` or `caldav`.
    pub kind: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_sync: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

/// `POST /v1/calendar/accounts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct NewCalendarAccount {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

/// A calendar of an account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarInfo {
    pub id: String,
    pub account_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

/// Answer of `POST /v1/calendar/accounts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectedAccount {
    pub account: CalendarAccount,
    pub calendars: Vec<CalendarInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CalendarAccountList {
    pub accounts: Vec<CalendarAccount>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CalendarList {
    pub calendars: Vec<CalendarInfo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<CalendarIssue>,
}

/// A source that failed while answering; its cached data was used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarIssue {
    pub account_id: String,
    /// `auth_failed`, `permission_denied`, `unsupported`, `unavailable`.
    pub code: String,
    pub message: String,
}

/// One occurrence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarEvent {
    pub calendar_id: String,
    pub account_id: String,
    pub calendar: String,
    pub uid: String,
    pub instance: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    /// RFC 3339 with the user's offset, or `YYYY-MM-DD` when `all_day`.
    pub start: String,
    /// RFC 3339 (exclusive), or the last day `YYYY-MM-DD` (inclusive) when `all_day`.
    pub end: String,
    pub all_day: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tz: Option<String>,
    /// `confirmed`, `tentative` or `cancelled`.
    pub status: String,
    pub busy: bool,
    pub recurring: bool,
    /// Invited people (change add-people-v0); empty when the source names none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attendees: Vec<Attendee>,
}

/// An attendee of an event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attendee {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
}

/// `GET /v1/calendar/events`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarEvents {
    /// The user's zone the times are written in.
    pub zone: String,
    pub from: String,
    pub to: String,
    pub events: Vec<CalendarEvent>,
    /// Some events come from a cache that could not be refreshed.
    #[serde(default)]
    pub stale: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<CalendarIssue>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusyInterval {
    pub start: String,
    pub end: String,
}

/// `GET /v1/calendar/freebusy`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FreeBusy {
    pub zone: String,
    pub from: String,
    pub to: String,
    pub busy: Vec<BusyInterval>,
    #[serde(default)]
    pub stale: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<CalendarIssue>,
}

/// `POST /v1/calendar/sync`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CalendarSynced {
    pub accounts: Vec<CalendarAccount>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<CalendarIssue>,
}

/// `DELETE /v1/calendar/accounts/{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarAccountDeleted {
    pub id: String,
    pub deleted: bool,
}

/// `GET /v1/calendar/watch`: whether the daemon observes EventKit changes and how many change
/// notifications it received since it started (self-test of live updates).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarWatchStatus {
    pub watching: bool,
    pub notifications: u64,
    /// RFC 3339 time of the last notification.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_notification: Option<String>,
}

/// `GET /v1/calendar/access`: the system calendar permission of the running daemon as macOS
/// reports it, never asking (change fix-calendar-access; `lh doctor`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarAccess {
    /// Whether the system has a calendar store (EventKit, macOS).
    pub supported: bool,
    /// `not_determined` | `restricted` | `denied` | `full_access` | `write_only`.
    pub access: String,
    /// Whether an EventKit account is connected.
    pub eventkit_connected: bool,
    /// What to do about `access`.
    pub hint: String,
}

/// SSE event name of [`CalendarChanged`] on `GET /v1/calendar/changes`.
pub const CALENDAR_CHANGED: &str = "calendar_changed";

/// SSE `calendar_changed`: a refresh found occurrences added, removed or changed on these days
/// (`YYYY-MM-DD` in the daemon's zone, sorted; add-calendar-live-updates).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarChanged {
    pub days: Vec<String>,
}
