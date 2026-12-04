## ADDED Requirements

### Requirement: Doctor calendar access check
`lh doctor` SHALL include a `calendar` check, last, from the daemon's `GET /v1/calendar/access`; `lh` SHALL NOT query the system calendar store itself. The check SHALL `warn` with the hint when an EventKit account is connected and access is not full. Otherwise it SHALL be `ok`: access full, no EventKit account, no system store, daemon unreachable, or daemon too old for the route (then it names `lh service update`).

#### Scenario: Doctor shows calendar access
- **WHEN** the daemon reports a connected EventKit account with access `not_determined`, `denied` or `full_access`, or no account, or is not running
- **THEN** the `calendar` line warns with `lh calendar connect eventkit` for `not_determined`, warns with System Settings → Privacy & Security for `denied`, is `ok` with «full access» for `full_access`, and is `ok` without an account or daemon
