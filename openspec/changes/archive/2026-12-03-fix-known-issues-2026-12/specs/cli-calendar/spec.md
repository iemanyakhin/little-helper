## ADDED Requirements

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
