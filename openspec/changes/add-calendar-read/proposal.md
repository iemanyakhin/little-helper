## Why

Phase 3 (docs/plans/phase-3.md, item B6) needs the user's calendar for the morning brief (B7), the weekly review ("calendar two weeks ahead") and the "what now" filter (time until the next event; concept §5.13, steps 4–5). Little Helper cannot read any calendar today. The concept (§5.13 table, §8 `Calendar` row) names EventKit on macOS and CalDAV on Linux; this change brings both, read-only.

## What Changes

- New crate `lh-calendar`: the `CalendarSource` trait (read-only: calendars, events in a range), event and calendar types, free/busy computation, iCalendar parsing with recurrence expansion (RRULE, RDATE, EXDATE, RECURRENCE-ID overrides, VTIMEZONE/IANA/UTC/floating times, all-day dates) on the maintained `calcard` crate, a CalDAV client (discovery via `/.well-known/caldav`, `current-user-principal`, `calendar-home-set`; `REPORT calendar-query` with a time range; Basic auth) and an adapter over EventKit.
- `lh-platform::calendar`: the `EventStore` trait (authorization status, explicit access request, calendars, event occurrences) with the macOS EventKit implementation (`objc2-event-kit`, compiled on macOS only), an `Unsupported` store elsewhere and a `FakeEventStore` for tests. The access request runs only on an explicit user action (`lh calendar connect eventkit`); reading never asks.
- Daemon: accounts and a cache of expanded occurrences in `lh.db` (migration `0007_calendar.sql`); CalDAV passwords in the OS secret store; API `GET|POST /v1/calendar/accounts`, `DELETE /v1/calendar/accounts/{id}`, `GET /v1/calendar/calendars`, `GET /v1/calendar/events?from=&to=`, `GET /v1/calendar/freebusy?from=&to=`, `POST /v1/calendar/sync`.
- Model tool `calendar_events {from, to}` (risk `read`, untrusted output), scoped to the `productivity` module.
- CLI: `lh calendar list`, `lh calendar events [--from D] [--to D | --days N] [--json]`, `lh calendar connect eventkit`, `lh calendar connect caldav --url URL --user NAME` (password from a prompt or `--password-stdin`), `lh calendar disconnect <id>`, `lh calendar sync`.
- `lhd` embeds an `Info.plist` with the calendar usage description on macOS and `scripts/dev-sign.sh` signs `lhd` with the calendar entitlement (hardened runtime needs it).

Out of scope (open tasks): live checks with the real EventKit permission and a real CalDAV account (user steps in `tasks.md`); writing events (blocks for goals, concept scenario 11); Google Calendar API; background sync and change notifications; a calendar screen; a `calendar` part toggle of the module (the module registry change is not archived yet).

## Capabilities

### New Capabilities
- `calendar-read`: calendar sources (EventKit, CalDAV), iCalendar parsing and recurrence expansion, the cache, free/busy, the daemon API and the `calendar_events` tool.
- `cli-calendar`: `lh calendar list|events|connect|disconnect|sync`.

### Modified Capabilities
None.

## Impact

New crate `crates/lh-calendar` (deps: `calcard` without default features, `chrono`/`chrono-tz` already in the lock file through Tauri, `quick-xml`, `reqwest`, `jiff`). `lh-platform`: `calendar` module; on macOS `objc2`, `objc2-foundation`, `objc2-event-kit`, `block2` (already in the lock file through Tauri) and a scoped `unsafe` exception for the EventKit file (design §4). `lhd`: `calendar.rs`, `calendar_api.rs`, `store/calendar.rs`, `tools/calendar.rs`, migration 7, `build.rs`, `Options::with_calendar`. `lh-proto`: `calendar` types. `lh-client`: calendar calls. `lh-cli`: `calendar` commands. `scripts/dev-sign.sh` and `scripts/entitlements/lhd.plist`.
