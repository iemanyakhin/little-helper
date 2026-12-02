# Tasks

## 1. Sources and parsing (`lh-calendar`, `lh-platform`)

- [x] 1.1 `lh_platform::calendar`: `EventStore` trait, `Access`, `EkCalendar`, `EkEvent`, `Unsupported`, `FakeEventStore`; macOS EventKit implementation (scoped `unsafe`, design §4)
- [x] 1.2 `lh-calendar` types, `CalendarSource`, free/busy; `EventKitSource` adapter
- [x] 1.3 `ical`: parse and expand with `calcard`, convert to `jiff`; tests `weekly_series_with_an_exception_date`, `moved_occurrence`, `daylight_saving_change_keeps_wall_time`, `all_day_and_floating_events`, `broken_component_skipped`
- [x] 1.4 CalDAV client (discovery, calendar-query, Basic auth, https-only, manual redirects keeping the method, credentials only to the same site); tests against a mock HTTP server (axum): `discovery_through_well_known`, `time_range_query`, `wrong_password`, `plain_http_refused`, `credentials_follow_only_the_same_site`, `multistatus_with_cdata_and_entities`
- [x] 1.5 EventKit adapter tests with the fake: `occurrences_from_a_source`, `reading_never_asks`

## 2. Daemon

- [x] 2.1 Migration `0007_calendar.sql`, `store/calendar.rs`; `lh-proto` calendar types
- [x] 2.2 `lhd::calendar::Calendar`: accounts (connect, disconnect, secrets), cache policy (15 min windows, stale on failure), free/busy, sync; `Options::with_calendar`, `Backends`
- [x] 2.3 API routes `/v1/calendar/*` (`crates/lhd/tests/calendar.rs`, fakes from `lh_calendar::fake` and `FakeEventStore`); tests `connect_asks_once`, `denied_access`, `not_on_linux`, `fresh_cache_answers`, `offline_source_gives_stale_data`, `disconnect_forgets`, `merged_busy_time`, `events_listed_in_order`, `range_too_long`, `unknown_account`, `wrong_password`, `plain_http_refused`, `password_kept_secret`, `declined_dialog`, `reading_never_asks`
- [x] 2.4 Tool `calendar_events` scoped to `productivity`; tests `tool_reads_events`, `tool_hidden_with_the_module_off`, `tool_limits`
- [x] 2.5 macOS: `crates/lhd/Info.plist` embedded by `build.rs`; `scripts/entitlements/lhd.plist` used by `scripts/dev-sign.sh` (checked: `otool -s __TEXT __info_plist` shows the section; an ad-hoc signed copy carries the entitlement and keeps identifier `dev.littlehelper.lhd`)

## 3. CLI

- [x] 3.1 `lh-client` calendar calls; `lh calendar list|events|connect|disconnect|sync`
- [x] 3.2 Tests `events_by_day`, `connect_caldav_with_the_password_on_stdin`, `no_calendar_connected`, `eventkit_unsupported` (`crates/lh-cli/tests/calendar.rs`)

## 4. Verification

- [x] 4.1 fmt, clippy, tests, `openspec validate --all --strict`; `LH_TEST_TEMP_KEYCHAIN=1 cargo test -p lh-cli --test dev_signing` with the entitlements. Not checked: a Linux build (no Linux target here; CI)
- [x] 4.2 Live check: EventKit (user, macOS; shows the system permission dialog once). Steps:
  1. `scripts/build-dev.sh` (signs `lhd` with the calendar entitlement), `lh service restart`.
  2. `codesign -d --entitlements - "$(which lhd)"` shows `com.apple.security.personal-information.calendars`; `otool -s __TEXT __info_plist "$(which lhd)" | head` is not empty.
  3. `lh calendar connect eventkit` → macOS asks "lhd would like full access to your calendar" → Allow → the command prints the account and the calendars of Calendar.app.
  4. `lh calendar events --days 7` matches Calendar.app (a recurring event, an all-day event, an event in another time zone).
  5. Revoke access in System Settings → Privacy & Security → Calendars, `lh calendar sync` → `permission_denied` with the settings hint, no dialog. Re-enable.
  6. `lh module enable productivity`; `lh chat "что у меня завтра в календаре?"` → the model calls `time_resolve` then `calendar_events`; the answer lists tomorrow's events.
- [ ] 4.3 Live check: a real CalDAV account (user; e.g. Fastmail or iCloud with an app password). Steps:
  1. iCloud: create an app-specific password at appleid.apple.com; `lh calendar connect caldav --url https://caldav.icloud.com/ --user <apple id>` and enter it.
  2. `lh calendar list` shows the iCloud calendars; `lh calendar events --days 14` matches; a recurring event with a deleted occurrence is shown without it.
  3. Wrong password → `auth_failed`, nothing stored. Wi-Fi off → `lh calendar events` shows cached events marked stale.
  4. `lh calendar disconnect <id>` → the account disappears and `security find-generic-password -s "Little Helper" -a calendar:<id>` finds nothing.

  Result 2026-12-02 (MacBook Pro, signed dev build): 4.2 passes — the user granted access via `lh calendar connect eventkit`; `lh calendar list` shows 9 calendars (iCloud, Google, subscribed, birthdays); `lh calendar events` lists today's events with locations; `lh brief --now` includes them. Found and fixed: multi-line locations broke the one-event-per-line CLI output (now collapsed; unit test `multi_line_location_printed_on_one_line`). 4.3 (real CalDAV account) not run yet: no CalDAV account is set up; Linux path covered by mock-server tests.

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 4.2 step 5 (revoke access → `permission_denied`) and step 6 (calendar question in chat); 4.3 real CalDAV account.
