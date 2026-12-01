# cli-memory Specification

## Purpose
Terminal access to a single fact with its history and source.

## Requirements

### Requirement: Show a fact
`lh memory show <id>` SHALL print the fact's text, kind, flags, validity, source (thread id and event seq or manual) and its full history (superseded versions with validity periods).

#### Scenario: History printed
- **WHEN** a fact was edited once and the user runs `lh memory show <new id>`
- **THEN** the output contains both versions with their validity periods
