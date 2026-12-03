## ADDED Requirements

### Requirement: Main run loop on macOS
On macOS `lhd` SHALL run the daemon on a worker thread and serve the main run loop on the main thread for its whole life, so that frameworks delivering work through the main run loop or main dispatch queue (EventKit change notifications) reach it. The process SHALL exit with the daemon's exit code.

#### Scenario: Daemon starts and stops with the main run loop
- **WHEN** `lhd` starts, logs «lhd listening» and receives SIGTERM
- **THEN** it exits successfully

### Requirement: EventKit notification self-test
Every EventKit change notification SHALL be counted and logged as «calendar change notification received». `GET /v1/calendar/watch` SHALL return `watching` (the observer runs), `notifications` (count since start) and `last_notification` (RFC 3339, when any).

#### Scenario: Watch self-test
- **WHEN** an EventKit account is connected, the observer runs and three change notifications arrive
- **THEN** `GET /v1/calendar/watch` reports `watching: true`, `notifications: 3` and a `last_notification` time

#### Scenario: Debounce waits for quiet time at most max
- **WHEN** the debounce starts with no notification, with a queued burst, and with a steady stream every 20 ms
- **THEN** it returns after about one quiet time, consumes the burst, and returns at `debounce_max` for the stream
