# cli-review Specification

## Purpose
The `lh review` commands: start or continue the weekly review, accept or skip proposals, finish it and list past reviews.

## Requirements

### Requirement: Weekly review from the command line
`lh review [--fresh] [--json]` SHALL start or continue the weekly review and print the intro, the steps with entries and numbered proposals, and a command hint. `lh review accept <n> [--title] [--date]`, `skip <n>`, `step <step>` and `finish` SHALL act on the open review and print what was done, or say how to start one. `lh review list` SHALL list reviews. A refused request SHALL exit with 1 and print the error.

#### Scenario: Start and print
- **WHEN** an action was due 2026-12-01 and the user runs `lh review` on Sunday 2026-12-06
- **THEN** the output has «Еженедельный обзор, 6 декабря.», the actions step with «Оплатить счёт — просрочено, срок 1 декабря» and «[1] Сделано  [2] Перенести на 13 декабря  [3] Снять»

#### Scenario: Accept, skip, step and finish
- **WHEN** the user runs `lh review`, `lh review accept 1`, `lh review skip 4`, `lh review step actions`, `lh review finish --json`, `lh review finish`, `lh review list`
- **THEN** the action is done, the outputs confirm each step, the JSON review is `done` with 1 accepted, the second finish says there is no open review and the list shows `done  manual  +1`

#### Scenario: Needs a title
- **WHEN** a project has no next action and the user runs `lh review accept 1` without and then with `--title`
- **THEN** the first exits with 1 naming `title`, the second succeeds

#### Scenario: Module off
- **WHEN** the module is off and the user runs `lh review`
- **THEN** the exit status is 1 and the output names `module_disabled`
