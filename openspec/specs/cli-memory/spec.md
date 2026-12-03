# cli-memory Specification

## Purpose
Terminal access to a single fact with its history and source.

## Requirements

### Requirement: Show a fact
`lh memory show <id>` SHALL print the fact's text, kind, flags, validity, source (thread id and event seq or manual) and its full history (superseded versions with validity periods).

#### Scenario: History printed
- **WHEN** a fact was edited once and the user runs `lh memory show <new id>`
- **THEN** the output contains both versions with their validity periods

### Requirement: Person facts cleanup command
`lh memory privatize-people` SHALL print the facts `POST /v1/memory/privatize-people` finds as a dry run; with `--apply` it SHALL mark them private and say that older git commits of the project still contain them.

#### Scenario: Dry run then apply
- **WHEN** the user runs `lh memory privatize-people` and then `lh memory privatize-people --apply`
- **THEN** the first prints the facts and changes nothing, the second marks them private
