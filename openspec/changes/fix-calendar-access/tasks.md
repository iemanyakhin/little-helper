## 1. Diagnosis (read-only)

- [x] 1.1 tccd log (`/usr/bin/log show --predicate 'process == "tccd"'`, 3 days): subject `<data>/bin/lhd` (responsible for the osascript helper) gets `authValue=1` for `kTCCServiceCalendar`. The same answer came back on 2026-12-03 when lhd was the accessor itself. No non-preflight request in 3 days.
- [x] 1.2 `lh.db`: last EventKit sync 2026-12-02 07:40Z, before `pin-service-binary` (f6a3301) moved the service path. The grant in System Settings belongs to `target/debug/lhd`.

## 2. Connect asks again

- [x] 2.1 `Calendar::connect`: an existing EventKit account plus `not_determined` asks once, keeps the account, refreshes its calendars, drops the cache and clears its error. With full access it answers 409 as before. lhd test `reconnect_asks_again_when_undecided` («Reconnect asks again when undecided»); existing `connect_asks_once`, `denied_access`, `declined_dialog`, `reading_never_asks`
- [x] 2.2 `lh_platform::calendar::access_hint`: a per-status text used by `EventStoreError` and connect (`not_determined` names `lh calendar connect eventkit` and the binary path)

## 3. Access status and doctor

- [x] 3.1 `GET /v1/calendar/access` (`lh_proto::calendar::CalendarAccess`, `Daemon::calendar_access`); covered in `reconnect_asks_again_when_undecided` («Access status never asks»)
- [x] 3.2 `lh doctor` `calendar` check (last); unit test `doctor_shows_calendar_access` («Doctor shows calendar access»); check order in `doctor_json_has_all_checks_and_warns_without_model_server`

## 4. Moved service binary

- [x] 4.1 `Pinned::moved_from` (set by `install_with` / `update_with`) and `Pinned::permission_note`, printed by `lh service install|update` on macOS; test `update_migrates_an_unpinned_service` («Update names a moved service binary»)

## 5. Docs

- [x] 5.1 ADR 0008 amendment (TCC attributes the helper to lhd; permissions follow the binary path); AGENTS.md lesson
- [x] 5.2 Swift helper not built (2026-12-04): a helper started by lhd is attributed to lhd, so it would not change the permission

## 6. Live check (user, MacBook Pro)

- [ ] 6.1 `scripts/build-dev.sh`, then `lh service update` (one Keychain approval)
- [ ] 6.2 `lh doctor`: the `calendar` line warns `not_determined` and names `lh calendar connect eventkit`
- [ ] 6.3 `lh calendar connect eventkit`: a macOS dialog names lhd → «Allow». Expected: «Connected macOS Calendar …» with the calendars, same account id as before
- [ ] 6.4 `lh calendar events`: today's events; `lh doctor` → `calendar` ok «full access … connected»
- [ ] 6.5 Optional: in System Settings → Privacy & Security → Calendars, remove the old lhd entry (the `target/debug` one) if two are listed
- [ ] 6.6 After the next rebuild + `lh service update`, `lh calendar events` still works without a dialog (same path, same signing identity)
