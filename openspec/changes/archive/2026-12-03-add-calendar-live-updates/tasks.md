## 1. Platform

- [x] 1.1 `EventStore::watch` + `EventStoreError::NoCalendarsVisible`; macOS observer thread with a run loop in `eventkit_macos.rs`; `FakeEventStore::notify_changed`, `set_blind_for`
- [x] 1.2 `EventKitSource` retries a blind read once after a delay; test `blind_store_recovers_on_the_retry`

## 2. CalDAV change tokens

- [x] 2.1 `CalendarSource::check_changes`; CalDAV `sync-collection` / PROPFIND `getctag`+`sync-token`; mock-server tests `sync_token_detects_a_change`, `ctag_unchanged_is_unchanged`, `invalid_sync_token_falls_back`

## 3. Daemon

- [x] 3.1 Settings `calendar.refresh_minutes`, `calendar.eventkit_refresh_minutes`; test `calendar_refresh_over_the_api`
- [x] 3.2 Freshness per kind; test `freshness_follows_the_setting`
- [x] 3.3 `calendar_live.rs`: watcher start, debounce, poller with backoff, fallback re-read, changed days; `GET /v1/calendar/changes`; tests `notification_refreshes_after_the_debounce`, `sync_announces_changed_days`, `unchanged_calendar_is_not_fetched`, `errors_back_off`, `missed_notification_caught_by_the_fallback`
- [x] 3.4 Scheduled/Telegram brief reads fresh; test `scheduled_brief_bypasses_the_cache`

## 4. Desktop

- [x] 4.1 `src-tauri`: follow `/v1/calendar/changes` → `calendar-changed`; command `calendar_sync`
- [x] 4.2 UI: reload on event, on focus after 60 s, «Обновить»; Vitest `calendar refreshes on event, focus and button`; Playwright `today: calendar refresh on event and button` both themes + axe

## 5. Checks

- [x] 5.1 fmt, clippy -D warnings, `cargo test --workspace`, `openspec validate --all --strict`, UI lint/test/build/e2e
- [x] 5.2 `scripts/build-dev.sh`, preview app copied (2026-12-02 21:16 MSK)
- [x] 5.3 Live check by the user (needs `lh service update`, one Keychain approval): open the preview app on Today, move an event in Calendar.app → Today updates within ~5 s without a click; `lh calendar events` shows it; «Обновить» works; `lh settings`/PATCH `calendar.refresh_minutes` for CalDAV. If Today does not update within seconds, EventKit posts the notification only on the main queue (design Risks) — the 15-min fallback still applies
  - Result (2026-12-03, user, checklist §3): `lh calendar watch --test` + event moved in Calendar.app → Today updated within seconds; «Обновить» works.

Open after archive (2026-12-03, see docs/acceptance/checklist-2026-12-03.md «Открыто после архивации»): 5.3 remainder: CalDAV `calendar.refresh_minutes` not checked live (no CalDAV account).
