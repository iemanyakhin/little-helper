# cli-brief Specification

## Purpose
The `lh brief` command: print the stored morning brief of today or another date and build a new one on demand.

## Requirements

### Requirement: Brief from the command line
`lh brief` SHALL print the newest stored brief of today, `lh brief --date YYYY-MM-DD` the newest of that date, and with `--now` SHALL build a new brief (for that date, default today) and print it. The text SHALL be followed by the reason when the plain text was used and by each channel that failed. When no brief exists it SHALL say how to build one. `--json` SHALL print the brief as the API returns it. A refused request (bad date, module off) SHALL exit with status 1 and print the error.

#### Scenario: Build now
- **WHEN** the user runs `lh brief --now` with an overdue action and no model, then `lh brief`
- **THEN** both outputs have "Сводка на вторник, 1 декабря." and the first also the overdue action and "(plain text: no model is set"

#### Scenario: No brief yet
- **WHEN** no brief exists and the user runs `lh brief`
- **THEN** the output says `lh brief --now`

#### Scenario: Another date as JSON
- **WHEN** the user runs `lh brief --now --date 2026-12-05 --json`, then `lh brief --date 2026-12-05`, then `lh brief --now --date 05.12.2026`
- **THEN** the first prints a brief for 2026-12-05 (`sat`, quiet day), the second prints "Сводка на субботу, 5 декабря.", the third exits with 1 and `invalid_request`

#### Scenario: Module off
- **WHEN** the module is off and the user runs `lh brief --now`
- **THEN** the exit status is 1 and the output says `lh module enable productivity`
