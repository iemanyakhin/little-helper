# cli-tasks Specification

## Purpose
The task list commands (`lh actions`, `lh projects`, `lh waiting`, `lh someday`, `lh done`): next actions and «what now», project and list views, completing items.

## Requirements

### Requirement: Next actions and what now
`lh actions` SHALL print the next actions grouped by context (`--deferred` includes deferred ones). With `--context` (repeatable), `--time`, `--energy` or `--now` it SHALL print the ranked "what now" list with reasons and the stalled projects (`--limit`). `--json` SHALL print the API answer.

#### Scenario: Grouped list
- **WHEN** next actions with contexts @телефон and @дом exist and the user runs `lh actions`
- **THEN** the output has a heading per context with its actions and ids

#### Scenario: What now from the command line
- **WHEN** the user runs `lh actions --context @телефон --time 15m --energy low`
- **THEN** only the actions that match are printed, in ranked order, with their reasons

#### Scenario: JSON
- **WHEN** the user runs `lh actions --now --json`
- **THEN** the output is the JSON answer of `GET /v1/now`

### Requirement: Projects, waiting and someday lists
`lh projects [--all]` SHALL print projects with their next-action counts and mark stalled ones; `lh waiting` SHALL print waiting items with the person and follow-up date and mark overdue ones; `lh someday` SHALL print someday items and projects. Each SHALL accept `--json` and work with the module off.

#### Scenario: Stalled project marked
- **WHEN** an active project has no next action and the user runs `lh projects`
- **THEN** its line says it has no next action

#### Scenario: Waiting and someday
- **WHEN** a waiting item for "Олег" and a someday item exist and the user runs `lh waiting` and `lh someday`
- **THEN** the first output has "Олег" and the follow-up date, the second has the someday item

### Requirement: Complete from the command line
`lh done <id>` SHALL complete the item, print its title, and say when its project is left without a next action. With the module off it SHALL exit with status 1 and say how to enable it.

#### Scenario: Done
- **WHEN** the user runs `lh done <id>` for the last next action of a project
- **THEN** the item is done and the output names the project as having no next action

#### Scenario: Module off
- **WHEN** the module is off and the user runs `lh done <id>`
- **THEN** the exit status is 1 and the output says `lh module enable productivity`
