## ADDED Requirements

### Requirement: Doctor warns about an outdated service
The `daemon` check of `lh doctor` SHALL compare the running daemon's health with this build: when the API level is lower or feature groups are missing it SHALL be `warn`, name the missing groups and suggest `lh service update`.

#### Scenario: Doctor warns about an outdated service
- **WHEN** the running daemon lists every feature group but `goals` and `workspaces`
- **THEN** the `daemon` check is `warn`, its message names `goals, workspaces` and `lh service update`
- **AND** with a daemon of the current build the check is `ok`
