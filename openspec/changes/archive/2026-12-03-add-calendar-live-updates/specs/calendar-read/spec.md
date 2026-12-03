## MODIFIED Requirements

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

## ADDED Requirements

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
