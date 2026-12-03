## Context

Reads go through `Calendar::events`: a range covered by a cached window younger than `FRESH_US` (15 min) is answered from `lh.db`, else the account is fetched. EventKit reads create a new `EKEventStore` per call; CalDAV reads run one `calendar-query` REPORT per calendar. There is no background refresh, so the cache only changes when something reads.

## Goals / Non-Goals

- Goals: changes visible within seconds (EventKit) or `calendar.refresh_minutes` (CalDAV); cheap polls; no extra permission prompts; testable without EventKit or a real server.
- Non-goals: incremental object sync (merging `sync-collection` deltas into the cache), writing to calendars, push for CalDAV (no standard).

## Decisions

### 1. Notifications in `lh-platform`
`EventStore::watch(on_change)` (default: `Unsupported`). On macOS it starts one thread that owns a long-lived `EKEventStore`, adds an `NSNotificationCenter` observer for `EKEventStoreChangedNotification` with that store as the object and no queue (the block runs on the posting thread and only calls `on_change`), then runs the thread's `NSRunLoop` forever. EventKit posts the notification from its own queue; the run loop keeps the thread and its store alive and serves any run-loop delivery. The `unsafe` stays in `eventkit_macos.rs`. `FakeEventStore::notify_changed()` calls the registered callbacks.

The daemon starts the watcher lazily, the first time the live loop sees a connected EventKit account with full access, so EventKit is still touched only for a connected account (calendar-read, "EventKit access only on explicit connect"). Creating the observer never shows a dialog.

### 2. Debounce and changed days
Notifications go into a channel. The debouncer waits until 2 s pass without another notification (at most 10 s after the first), then for every EventKit account: deletes its cached windows (so a failed re-read is not answered from the old cache as fresh), fetches today plus `SYNC_DAYS` (14) days, and compares the cached occurrences before and after by (uid, instance, title, location, when, status, transparency, calendar). The days (in the daemon's zone) touched by any difference go out as `calendar_changed {days: ["YYYY-MM-DD", …]}` on a broadcast channel behind `GET /v1/calendar/changes` (SSE, same shape as the other `/events` streams; `/v1/calendar/events` is already the event list). Nothing is sent when nothing changed. `lh calendar sync` and the fallback re-reads announce the same way.

### 3. Blind store
`pick_calendars` now fails with `EventStoreError::NoCalendarsVisible` (mapped to `unavailable`). `EventKitSource` retries such a read once after `BLIND_RETRY` (2 s); the real store makes a new `EKEventStore` for every call, so the retry uses a fresh store. Only the second failure reaches the caller.

### 4. CalDAV change tokens
`CalendarSource::check_changes(calendars, known)` returns, per calendar, whether it changed since `known` and the new token; the default (EventKit, fakes) says "changed, no token". CalDAV:
- known `sync-token` → `REPORT sync-collection` (Depth 0, `sync-level 1`, `getetag`); any response member means changed; the new token comes from the multistatus. A 403/409/412/400 (token no longer valid) falls back to PROPFIND and counts as changed.
- otherwise → `PROPFIND` Depth 0 for `DAV:sync-token` and `CS:getctag`; the token is the sync-token if present, else the ctag; changed when it differs from `known` or there is none.
Tokens live in memory per (account, calendar): after a daemon restart the first poll re-fetches once. No migration.

The poll fetches only the changed calendars (`store_calendar_window` with a calendar filter) when a cached window already covers today plus 14 days, else all of them; when nothing changed it only marks the account's windows synced now (`touch_calendar_windows`), which keeps reads answering from the cache. A change also drops the account's other windows, which may hold old copies of the changed calendars.

### 5. Intervals
`calendar.refresh_minutes` (default 2, 1–1440): CalDAV poll interval and CalDAV cache freshness. `calendar.eventkit_refresh_minutes` (default 15, 1–1440): EventKit cache freshness and its fallback re-read. One setting per source kind keeps the defaults honest (notifications make EventKit polling mostly redundant) and both are read on every tick, so a PATCH applies without a restart. The live loop ticks every 30 s; a failed check doubles the account's wait (at most 60 min) until it succeeds.

### 6. Briefs
`range_calendar(…, force)`: scheduled and Telegram briefs pass `force = true` (fresh read, blind retry included); the manual one and the review keep the cache.

### 7. Desktop
`src-tauri` follows `/v1/calendar/changes` like the reminder and review streams and emits `calendar-changed` to the main window (no system notification). The Today page reloads its calendar on that event, on window focus when its last load is older than 60 s, and on «Обновить» (`calendar_sync` → `POST /v1/calendar/sync`, then reload).

## Risks / Trade-offs

- If EventKit ever delivers the notification only on the main queue, the observer thread never hears it; the fallback re-read (15 min) still bounds the delay. The user's live check (edit an event in Calendar.app) confirms delivery.
- Servers without sync-token and ctag are re-fetched every poll (as before, but every 2 minutes); `calendar.refresh_minutes` can be raised.
