# cli-goals Specification

## Purpose
The `lh goals` commands: list, show and add goals, record check-ins, analyse and accept or reject proposals, record reflections and delete goals.

## Requirements

### Requirement: Goals from the command line
`lh goals` SHALL list goals with percent, schedule status, trend and flags (`list [--all]`), show one goal (`show`), add a goal with framework, level, area, why, target and key results (`add`), record a check-in (`checkin <id> <value|done>`), analyse (`analyze`), accept or reject a proposal (`accept`, `reject`), record a reflection (`reflect -a …`) and delete a goal (`delete`); `--json` SHALL print the API objects.

#### Scenario: Add, check in and list
- **WHEN** the user runs `lh goals add "Пробежать полумарафон" --framework smart --target 2027-05-01 --metric "Длинная пробежка:0:21:км"`, then `lh goals checkin <id> 12`
- **THEN** `lh goals list` shows the goal with 57 % and its schedule status

#### Scenario: Analyze from the command line
- **WHEN** the user runs `lh goals analyze <id>` and then `lh goals accept <id>`
- **THEN** the proposal is printed with the computed due date and the next action appears in `lh actions`

#### Scenario: Part off
- **WHEN** part `goals` is off and the user runs `lh goals add …`
- **THEN** the command fails with a message naming how to turn it on
