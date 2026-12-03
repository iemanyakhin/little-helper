# cli-calendar Specification

## Purpose
The `lh calendar` commands: connect and disconnect calendar sources, list calendars, show events and sync.

## Requirements

### Requirement: Calendar commands
The CLI SHALL provide `lh calendar list` (accounts and their calendars), `lh calendar events [--from DATE] [--to DATE | --days N] [--json]` (default: today), `lh calendar connect eventkit`, `lh calendar connect caldav --url URL --user NAME [--name NAME] [--password-stdin]`, `lh calendar disconnect <id>` and `lh calendar sync`. Without `--password-stdin` the password SHALL be read from a hidden prompt; it SHALL never be accepted as a command-line argument.

#### Scenario: Events by day
- **GIVEN** a connected account with an event "Стоматолог" on 2026-12-02 at 10:00
- **WHEN** the user runs `lh calendar events --from 2026-12-02`
- **THEN** the output has a heading for 2 December and a line with `10:00` and "Стоматолог"

#### Scenario: Connect CalDAV with the password on stdin
- **WHEN** the user runs `echo secret | lh calendar connect caldav --url https://dav.example.com/ --user me --password-stdin`
- **THEN** the CLI sends the URL, user and password to the daemon and prints the account id and calendars

#### Scenario: No calendar connected
- **WHEN** the user runs `lh calendar events` with no account
- **THEN** the CLI says no calendar is connected and names `lh calendar connect`

### Requirement: Watch command
`lh calendar watch` SHALL print whether the daemon's EventKit observer is on and how many change notifications it received, without accessing EventKit itself.

#### Scenario: Watch self-test without EventKit
- **WHEN** no EventKit account is connected and the user runs `lh calendar watch`, then `lh calendar watch --test --timeout 1`
- **THEN** the first prints «EventKit observer: off» with 0 notifications and succeeds; the second names `lh calendar connect eventkit` and exits 1

### Requirement: Watch test mode
`lh calendar watch --test` SHALL, when the observer is on, ask the user to change an event in Calendar.app and poll until the count grows (print «calendar change notification received», exit 0) or `--timeout` seconds pass (default 120; exit 1, explaining the periodic re-read). When the observer is off it SHALL say how to connect EventKit and exit 1 without waiting.

#### Scenario: Test mode with the observer off
- **WHEN** `lh calendar watch --test` runs while no EventKit account is connected
- **THEN** it names `lh calendar connect eventkit` and exits 1 at once
