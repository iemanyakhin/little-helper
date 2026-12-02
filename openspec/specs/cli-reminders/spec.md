# cli-reminders Specification

## Purpose
The `lh remind` and `lh reminders` commands: set explicit reminders by a phrase or time and list or cancel them.

## Requirements

### Requirement: Reminders from the command line
`lh remind <text…> [--at <when>] [--json]` SHALL create an explicit reminder (the time phrase taken from the text without `--at`) and print its moment and text. `lh reminders [--all] [--json]` SHALL list reminders that have not gone out (all with `--all`), oldest first; `lh reminders cancel <id>` SHALL cancel one. A refused request SHALL exit with 1 and print the error.

#### Scenario: Remind by a phrase
- **WHEN** on 2026-12-01 the user runs `lh remind завтра в 10 позвонить Олегу`, `lh remind "купить хлеб" --at "в пятницу в 18:00" --json`, `lh reminders`, `lh reminders cancel <id>` twice and `lh reminders --all`
- **THEN** the outputs say «Напомню 2026-12-02 10:00: позвонить Олегу», the JSON is due `2026-12-04T18:00:00+03:00`, the list shows both, the first cancel succeeds, the second exits with 1 and `conflict`, the full list shows the cancelled one

#### Scenario: No time in the text
- **WHEN** the user runs `lh remind позвонить Олегу`
- **THEN** the exit status is 1 with `invalid_request` and `lh reminders` says «Напоминаний нет.»
