# fix-calendar-access

## Why

Live bug 2026-12-04 on the MacBook Pro: `lhd` logs «calendar fetch failed: no access to calendars (not_determined)» although System Settings → Privacy & Security → Calendars shows lhd as allowed.

Diagnosis (read-only, tccd unified log `log show --predicate 'process == "tccd"'`, 3 days; `lh.db`):

- TCC attributes the osascript helper of ADR 0008 to `lhd`: `AUTHREQ_ATTRIBUTION responsible=dev.littlehelper.lhd`, `AUTHREQ_SUBJECT=<data>/bin/lhd`. The answer is `authValue=1` (unknown) for that subject. The same answer came back on 2026-12-03 while `lhd` still called EventKit in process, so the JXA helper is not the cause.
- The EventKit account last synced on 2026-12-02 07:40Z. At 09:05Z `pin-service-binary` moved the service from `target/debug/lhd` to `<data>/bin/lhd`. macOS keys the permission of a bare executable (no app bundle) by its path, together with its code requirement. The grant in System Settings belongs to the old path, and the new path was never asked.
- `lh calendar connect eventkit` answered `already_connected` before it checked access, so the user had no way to get the dialog again short of disconnecting, which loses the calendar selection.

## What changes

- Connecting EventKit while an EventKit account exists asks the system again when access is `not_determined`, keeps the account, re-reads its calendars and clears its error. With full access it stays `already_connected`.
- Access error texts say what to do per status. `not_determined` says to run `lh calendar connect eventkit` and explains that permissions follow the binary path.
- `GET /v1/calendar/access` reports the daemon's calendar permission and never asks. `lh doctor` gets a `calendar` check that uses it.
- `lh service install|update` print a note on macOS when the service binary path changed: calendar and microphone access must be granted once for the new path.
- ADR 0008 is amended with the TCC finding. AGENTS.md records the TCC-by-path rule.

The Swift helper considered on 2026-12-04 is not built. A helper started by `lhd` is attributed to `lhd` in the same way, so it would not change the permission.
