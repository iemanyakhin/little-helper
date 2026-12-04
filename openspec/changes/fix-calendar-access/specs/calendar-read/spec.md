## MODIFIED Requirements

### Requirement: EventKit access only on explicit connect
On macOS the daemon SHALL ask the system for calendar access only when the user connects EventKit (`POST /v1/calendar/accounts` with kind `eventkit`) and the access was never decided. This also applies when an EventKit account already exists: the system then reports `not_determined` for a new daemon binary path, because macOS keys the permission of a bare executable by its path. If access is full afterwards, the existing account SHALL be kept, its calendars re-read and its error cleared. With full access already granted, connecting again SHALL answer 409 `already_connected` without asking. Reading SHALL check the authorization status and SHALL NOT ask; without full access it SHALL fail with `permission_denied`, and the message SHALL say what to do for that status (`not_determined`: run `lh calendar connect eventkit`; `denied`: System Settings → Privacy & Security → Calendars). On other systems EventKit SHALL be `unsupported`.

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

#### Scenario: Reconnect asks again when undecided
- **GIVEN** a connected EventKit account and access now `not_determined` (the service runs another lhd path)
- **WHEN** events are requested, the access is checked, and then the user connects EventKit and grants access
- **THEN** the events answer carries a `permission_denied` issue naming `lh calendar connect eventkit`, `GET /v1/calendar/access` reports `not_determined` without asking, connect asks exactly once and keeps the account with its calendars, events read again, and a further connect answers 409 without asking

#### Scenario: Not on Linux
- **WHEN** EventKit is connected on a system without EventKit
- **THEN** the API answers 501 `unsupported`

## ADDED Requirements

### Requirement: Calendar access status
`GET /v1/calendar/access` SHALL report whether a system calendar store exists, the daemon's calendar authorization (`not_determined`, `restricted`, `denied`, `full_access`, `write_only`), whether an EventKit account is connected, and a hint what to do. It SHALL NOT ask the system.

#### Scenario: Access status never asks
- **GIVEN** a connected EventKit account and access `not_determined`
- **WHEN** a client reads `GET /v1/calendar/access`
- **THEN** it gets `not_determined` with `eventkit_connected: true` and no access request is made
