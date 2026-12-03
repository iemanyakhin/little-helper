## Why

The calendar cache is fresh for a fixed 15 minutes (`FRESH_US`), so an event moved in Calendar.app or on the CalDAV server shows up in Today, the brief and the tools up to 15 minutes late; only `lh calendar sync` forces a re-read. On 2026-12-02 09:00 the scheduled brief also hit an EventKit store that saw no calendars (efcffc0 now reports that as unreadable instead of an empty day); one retry with a new store a moment later would usually have read the day.

## What Changes

- **EventKit change notifications**: `lh-platform` observes `EKEventStoreChangedNotification` on a dedicated thread with its own run loop (only once an EventKit account is connected; observing never asks for access). The daemon debounces notifications (2 s, at most 10 s), forgets the account's cached windows, re-reads today plus 14 days and announces the changed days over SSE (`GET /v1/calendar/changes`, event `calendar_changed {days}`).
- **Blind store retry**: a read in which the system store sees none of the account's calendars is retried once, with a new store, after a short delay (2 s) before it is reported `unavailable`.
- **CalDAV polling**: every `calendar.refresh_minutes` (default 2) the daemon checks each CalDAV calendar's change token: RFC 6578 `sync-collection` with the last `sync-token` where the server gives one, else `getctag` (PROPFIND, Depth 0). Only changed calendars are re-fetched (today plus 14 days); unchanged ones only mark the cache fresh. Errors back off (doubling, at most 60 min).
- **Freshness from settings**: the hard-coded 15 minutes becomes `calendar.refresh_minutes` (CalDAV, default 2) and `calendar.eventkit_refresh_minutes` (EventKit, default 15, since notifications cover it). The same intervals drive a fallback re-read of every account, so a missed notification is caught. Both keys are in the settings schema (PATCH works). `lh calendar sync` stays.
- **Scheduled and Telegram briefs read fresh**: they bypass the cache (with the blind-store retry).
- **Desktop app**: the app follows `/v1/calendar/changes` and reloads Today's calendar on `calendar_changed`, on window focus when the last load is older than a minute, and on a small «Обновить» button in the calendar block (`POST /v1/calendar/sync`).

## Capabilities

### New Capabilities
None.

### Modified Capabilities
- `calendar-read`: cache freshness from settings, change notifications and the changes stream, CalDAV change tokens, blind-store retry.
- `daily-brief`: scheduled and Telegram briefs read the calendar fresh.
- `settings`: `calendar.refresh_minutes`, `calendar.eventkit_refresh_minutes`.
- `desktop-shell`: Today's calendar refreshes live and has «Обновить».

## Impact

- `crates/lh-platform/src/calendar.rs` (`EventStore::watch`, `EventStoreError::NoCalendarsVisible`, fake notifications), `calendar/eventkit_macos.rs` (observer thread; still the only `unsafe` file).
- `crates/lh-calendar` (`CalendarSource::check_changes`, CalDAV `sync-collection`/`getctag`, blind retry in `EventKitSource`).
- `crates/lhd/src/calendar.rs`, new `calendar_live.rs` (watcher, poller, debounce), `calendar_api.rs` (SSE), `store/calendar.rs`, `settings.rs`, `brief.rs`, `lib.rs` (start the live task).
- `crates/lh-proto/src/calendar.rs` (`CalendarChanged`).
- Desktop: `src-tauri` (watcher, `calendar_sync` command), UI Today calendar block.
