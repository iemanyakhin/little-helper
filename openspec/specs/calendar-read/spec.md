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
A read in which the system store sees none of the account's calendars SHALL fail with `unavailable`, never succeed with no events: EventKit answers a store that is not connected to its daemon with no calendars and no events instead of an error, and such an answer must not be cached as an empty day.

#### Scenario: Store that sees no calendars
- **GIVEN** a connected EventKit account with an event cached for a day, and the cache has expired
- **WHEN** the day is requested again while the system store sees none of the calendars
- **THEN** the cached event is returned with `stale: true` and an `unavailable` issue

### Requirement: Calendar cache
The daemon SHALL keep accounts, calendars and fetched occurrences in `lh.db`. A range covered by a fetch younger than 15 minutes SHALL be answered from the cache without contacting the source. When a source fails, the cached occurrences SHALL be returned marked stale with the failure as an issue. Disconnecting an account SHALL delete its cached data and its secret.

#### Scenario: Fresh cache answers
- **WHEN** the same day is requested twice within 15 minutes
- **THEN** the source is queried once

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
