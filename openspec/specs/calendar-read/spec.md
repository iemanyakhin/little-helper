# calendar-read Specification

## Purpose
Read-only access to the user's calendars (EventKit on macOS, CalDAV elsewhere): recurrence and time zones, a local cache with staleness, free/busy, the calendar API and a model tool, without ever writing events.

## Requirements

### Requirement: Read-only calendar sources
The daemon SHALL read calendars through a `CalendarSource` interface with two kinds, `eventkit` (macOS) and `caldav` (any OS), that lists calendars and returns the occurrences of events overlapping a time range. The interface SHALL have no operation that creates, changes or deletes calendar data.

#### Scenario: Occurrences from a source
- **GIVEN** a source with a calendar holding a one-off event on 2026-12-02 10:00–11:00 Europe/Moscow
- **WHEN** events from 2026-12-02 to 2026-12-02 (whole day) are requested
- **THEN** one event is returned with start `2026-12-02T10:00:00+03:00`, end `2026-12-02T11:00:00+03:00`, its title and calendar

### Requirement: iCalendar recurrence and time zones
CalDAV objects SHALL be parsed as iCalendar and expanded into occurrences in code: RRULE with COUNT/UNTIL/INTERVAL/BYDAY, RDATE, EXDATE, RECURRENCE-ID overrides, TZID with VTIMEZONE or IANA names, UTC times, floating times (read in the user's zone) and all-day dates. Occurrences SHALL keep their local wall time across daylight-saving changes of their zone. A component that cannot be read SHALL be skipped without failing the other events.

#### Scenario: Weekly series with an exception date
- **GIVEN** a weekly event on Mondays 09:00 Europe/Berlin from 2026-11-02 with `EXDATE` 2026-11-16 09:00
- **WHEN** November 2026 is expanded
- **THEN** occurrences are on 2, 9, 23 and 30 November at 09:00 Berlin time and none on 16 November

#### Scenario: Moved occurrence
- **GIVEN** a daily series at 10:00 UTC with an override whose `RECURRENCE-ID` is the third day and whose start is 15:00 UTC
- **WHEN** the first five days are expanded
- **THEN** five occurrences are returned, the third at 15:00 UTC with the override's title, the others at 10:00 UTC

#### Scenario: Daylight saving change keeps wall time
- **GIVEN** a daily event at 09:00 in an Outlook VTIMEZONE named "Eastern Standard Time"
- **WHEN** 2026-10-31 to 2026-11-02 is expanded (DST ends on 2026-11-01)
- **THEN** each occurrence starts at 09:00 local time, i.e. 13:00 UTC before the change and 14:00 UTC after

#### Scenario: All-day and floating events
- **GIVEN** the user's zone Europe/Moscow, an all-day event `DTSTART;VALUE=DATE:20261203` and a floating event `DTSTART:20261203T120000`
- **WHEN** 3 December is expanded
- **THEN** the all-day event has start and end date 2026-12-03 and the floating event starts at `2026-12-03T12:00:00+03:00`

#### Scenario: Broken component skipped
- **GIVEN** a calendar object with one event without `DTSTART` and one valid event
- **WHEN** it is parsed
- **THEN** the valid event is returned and no error fails the request

### Requirement: CalDAV access
Connecting a CalDAV account SHALL discover the event calendars from the given URL (itself or `/.well-known/caldav`, then the principal and calendar home) with HTTP Basic authentication. Events SHALL be fetched with a `calendar-query` REPORT limited to the requested range. Only `https` URLs SHALL be accepted, except loopback hosts. The password SHALL stay in the secret store, never in API answers or logs. Rejected credentials SHALL give `auth_failed`.

#### Scenario: Discovery through well-known
- **GIVEN** a CalDAV server whose root redirects `/.well-known/caldav` to a principal with a calendar home holding a calendar "Work" and an address book
- **WHEN** the user connects with the server's root URL
- **THEN** the account lists exactly the calendar "Work"

#### Scenario: Time-range query
- **WHEN** events for 2026-12-02 are requested from a connected CalDAV account
- **THEN** the server receives a REPORT whose `time-range` is the day in UTC and the returned objects are expanded

#### Scenario: Wrong password
- **WHEN** the server answers 401 during connect
- **THEN** the API answers 400 `auth_failed` and no account or secret is stored

#### Scenario: Plain HTTP refused
- **WHEN** a client connects with `http://caldav.example.com/`
- **THEN** the API answers 400 `invalid_request` and nothing is contacted

### Requirement: EventKit access only on explicit connect
On macOS the daemon SHALL ask the system for calendar access only when the user connects EventKit (`POST /v1/calendar/accounts` with kind `eventkit`) and the access was never decided. Reading SHALL check the authorization status and SHALL NOT ask; without full access it SHALL fail with `permission_denied`. On other systems EventKit SHALL be `unsupported`.

#### Scenario: Connect asks once
- **GIVEN** EventKit access was never decided and the user grants it
- **WHEN** the user connects EventKit
- **THEN** the system is asked exactly once and an `eventkit` account with the system's calendars is created

#### Scenario: Denied access
- **GIVEN** EventKit access is denied
- **WHEN** the user connects EventKit
- **THEN** the API answers 403 `permission_denied` naming System Settings → Privacy & Security → Calendars, and the system is not asked

#### Scenario: Reading never asks
- **GIVEN** a connected EventKit account whose access was revoked later
- **WHEN** events are requested
- **THEN** no access request is made and the answer carries a `permission_denied` issue for that account

#### Scenario: Not on Linux
- **WHEN** EventKit is connected on a system without EventKit
- **THEN** the API answers 501 `unsupported`

### Requirement: EventKit store that sees no calendars
A read in which the system store sees none of the account's calendars SHALL be retried once, with a new store, after a short delay (2 s); only when the retry also sees none SHALL it fail with `unavailable`, never succeed with no events: EventKit answers a store that is not connected to its daemon with no calendars and no events instead of an error, and such an answer must not be cached as an empty day.

#### Scenario: Store that sees no calendars
- **GIVEN** a connected EventKit account with an event cached for a day, and the cache has expired
- **WHEN** the day is requested again while the system store sees none of the calendars
- **THEN** the cached event is returned with `stale: true` and an `unavailable` issue

#### Scenario: Blind store recovers on the retry
- **GIVEN** a connected EventKit account whose store sees no calendars on the first read only
- **WHEN** the day is requested
- **THEN** the store is read twice and the day's events are returned with `stale: false`

### Requirement: Calendar cache
The daemon SHALL keep accounts, calendars and fetched occurrences in `lh.db`. A range covered by a fetch younger than the account's refresh interval (`calendar.refresh_minutes` for CalDAV, `calendar.eventkit_refresh_minutes` for EventKit) SHALL be answered from the cache without contacting the source. When a source fails, the cached occurrences SHALL be returned marked stale with the failure as an issue. Disconnecting an account SHALL delete its cached data and its secret.

#### Scenario: Fresh cache answers
- **WHEN** the same day is requested twice within the refresh interval
- **THEN** the source is queried once

#### Scenario: Freshness follows the setting
- **GIVEN** `calendar.eventkit_refresh_minutes: 1`
- **WHEN** a day is requested, and again 2 minutes later
- **THEN** the source is queried twice

#### Scenario: Offline source gives stale data
- **GIVEN** a day was fetched and the cache has expired
- **WHEN** the day is requested again and the source fails
- **THEN** the earlier events are returned with `stale: true` and an issue with code `unavailable`

#### Scenario: Disconnect forgets
- **WHEN** a CalDAV account is disconnected
- **THEN** its calendars and events are gone from the API and its password is deleted from the secret store

### Requirement: Free/busy
The daemon SHALL compute busy intervals for a range from the occurrences: an occurrence is busy unless it is cancelled, marked free (transparent), or an all-day event without an explicit busy mark; tentative is busy. Intervals SHALL be clipped to the range and merged.

#### Scenario: Merged busy time
- **GIVEN** events 10:00–11:00, 10:30–12:00, a transparent event 13:00–14:00, a cancelled event 15:00–16:00 and an all-day event on the same day
- **WHEN** free/busy for that day is requested
- **THEN** the only busy interval is 10:00–12:00

### Requirement: Calendar API
The daemon SHALL serve `GET|POST /v1/calendar/accounts`, `DELETE /v1/calendar/accounts/{id}`, `GET /v1/calendar/calendars`, `GET /v1/calendar/events`, `GET /v1/calendar/freebusy` and `POST /v1/calendar/sync`. Timed events SHALL carry RFC 3339 times with the user's offset and all-day events dates with an inclusive last day. Unknown accounts SHALL give 404 `not_found`.

#### Scenario: Unknown account
- **WHEN** a client deletes `/v1/calendar/accounts/nope`
- **THEN** the daemon answers 404 `not_found`

#### Scenario: Events listed in order
- **GIVEN** an account with an all-day event and two timed events on one day
- **WHEN** a client requests that day
- **THEN** the all-day event comes first, then the timed events by start

### Requirement: Calendar ranges
`from` and `to` SHALL accept a date in the user's zone (`to` includes that day) or an RFC 3339 instant. A range that is empty, reversed or longer than 92 days SHALL give 400 `invalid_request`.

#### Scenario: Range too long
- **WHEN** a client requests events from 2026-01-01 to 2026-12-31
- **THEN** the daemon answers 400 `invalid_request`

### Requirement: Calendar tool for the model
The tool `calendar_events` SHALL return the user's events for a range of at most 31 days (risk `read`, output marked untrusted), offered only while the `productivity` module is on. Its arguments SHALL be dates or instants computed by code, not by the model. Without a connected account it SHALL say how to connect one.

#### Scenario: Tool reads events
- **GIVEN** the productivity module is on and an account has an event "Стоматолог" tomorrow at 10:00
- **WHEN** the model calls `calendar_events` with tomorrow's date
- **THEN** the result lists the event with its start time and is wrapped as untrusted data

#### Scenario: Tool hidden with the module off
- **WHEN** the productivity module is off
- **THEN** the model request does not list `calendar_events`

### Requirement: EventKit change notifications
Once an EventKit account is connected, the daemon SHALL observe the system store's change notification (`EKEventStoreChangedNotification`) without asking for access. Notifications SHALL be debounced (2 s of quiet, at most 10 s after the first); then the daemon SHALL drop the account's cached windows, re-read today plus 14 days and announce the changed days.

#### Scenario: Notification refreshes after the debounce
- **GIVEN** a connected EventKit account with today's events cached
- **WHEN** an event is moved and the store sends three change notifications within a second
- **THEN** the store is read once after the debounce and one `calendar_changed` event names today's date

### Requirement: Calendar changes stream
`GET /v1/calendar/changes` SHALL be an SSE stream of `calendar_changed` events `{days: ["YYYY-MM-DD", …]}` (the daemon's zone, sorted) sent whenever a refresh (notification, poll, fallback re-read or `POST /v1/calendar/sync`) finds occurrences added, removed or changed on those days. A refresh that changes nothing SHALL send nothing.

#### Scenario: Sync announces changed days
- **GIVEN** a subscriber on `/v1/calendar/changes`, a synced account, and an event then added in the source for a day without other changes
- **WHEN** `POST /v1/calendar/sync` runs
- **THEN** the subscriber receives `calendar_changed` with that date only, and a second sync sends nothing

### Requirement: CalDAV change polling
Every `calendar.refresh_minutes` the daemon SHALL check each CalDAV calendar for changes: with `sync-collection` (RFC 6578) from the last `sync-token` where the server gives one, else by comparing `getctag`. Only changed calendars SHALL be re-fetched (today plus 14 days); when none changed, the account's cache SHALL be marked fresh without fetching. A failed check SHALL double the account's wait, up to 60 minutes, until a check succeeds.

#### Scenario: Unchanged calendar is not fetched
- **GIVEN** a CalDAV account polled once
- **WHEN** it is polled again and the server's ctag and sync-token are unchanged
- **THEN** no calendar-query REPORT is sent and no `calendar_changed` event is sent

#### Scenario: Sync token detects a change
- **GIVEN** a CalDAV calendar with a sync-token
- **WHEN** the server reports a changed member for the last token
- **THEN** only that calendar is queried and the new token is kept

#### Scenario: Errors back off
- **WHEN** the server fails three checks in a row
- **THEN** the waits before the next checks are 2, 4 and 8 times the interval

### Requirement: Fallback refresh
Every account SHALL be re-read in the background at least once per its refresh interval (EventKit: `calendar.eventkit_refresh_minutes`), so a missed notification is noticed and announced; `lh calendar sync` SHALL keep forcing a full re-read.

#### Scenario: Missed notification caught by the fallback
- **GIVEN** a connected EventKit account and an event added without a notification
- **WHEN** the EventKit refresh interval passes
- **THEN** the event is read and announced in `calendar_changed`

### Requirement: Attendees
Events SHALL carry attendees: iCalendar `ATTENDEE` (`CN`, `mailto:` address lowercased) and EventKit participants (name, `mailto:` URL, the current user left out); they SHALL be cached and returned by the API.

#### Scenario: Attendees
- **WHEN** an event has `ATTENDEE;CN=Анна Котова:mailto:Anna@Example.com`, `ATTENDEE:MAILTO:bob@example.com` and a room without email
- **THEN** the event has three attendees with names and lowercase emails where given

### Requirement: Main run loop on macOS
On macOS `lhd` SHALL run the daemon on a worker thread and serve the main run loop on the main thread for its whole life, so that frameworks delivering work through the main run loop or main dispatch queue (EventKit change notifications) reach it. The process SHALL exit with the daemon's exit code.

#### Scenario: Daemon starts and stops with the main run loop
- **WHEN** `lhd` starts, logs «lhd listening» and receives SIGTERM
- **THEN** it exits successfully

### Requirement: EventKit notification self-test
Every EventKit change notification SHALL be counted and logged as «calendar change notification received». `GET /v1/calendar/watch` SHALL return `watching` (the observer runs), `notifications` (count since start) and `last_notification` (RFC 3339, when any).

#### Scenario: Watch self-test
- **WHEN** an EventKit account is connected, the observer runs and three change notifications arrive
- **THEN** `GET /v1/calendar/watch` reports `watching: true`, `notifications: 3` and a `last_notification` time

#### Scenario: Debounce waits for quiet time at most max
- **WHEN** the debounce starts with no notification, with a queued burst, and with a steady stream every 20 ms
- **THEN** it returns after about one quiet time, consumes the burst, and returns at `debounce_max` for the stream

### Requirement: EventKit through a helper process
On macOS EventKit SHALL be read through a helper process (`/usr/bin/osascript` running JavaScript for Automation) that prints JSON, so the workspace has no `unsafe` code and `lh-platform` forbids it. Change notifications SHALL come from a long-lived helper with its own run loop, restarted when it exits; the helper SHALL exit when the daemon is gone. `lhd` SHALL NOT need to serve its main run loop (this replaces «Main run loop on macOS» of change fix-known-issues-2026-12).

#### Scenario: EventKit read through the helper keeps every field
- **WHEN** the helper answers with an event with time zone, status, availability, recurrence and attendees (one with a `MAILTO:` URL, one with a blank name, one with a non-mail URL)
- **THEN** the parsed event has the same fields, the email lowercased without the scheme, and asking for calendars none of which is visible is an error

#### Scenario: No unsafe code in the workspace
- **WHEN** the workspace is built
- **THEN** every crate, `lh-platform` included, has `unsafe_code` forbidden
