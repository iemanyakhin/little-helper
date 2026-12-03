## MODIFIED Requirements

### Requirement: Agent list tools
The tools `tasks_now` and `tasks_list` (risk `read`) and `task_add` and `task_update` (risk `write`) SHALL belong to the `productivity` module. `task_add` and `task_update` SHALL run without an approval card and report the item or change with undo (spec agent-loop, «Undoable actions»): undo SHALL delete an added item and restore the previous state of a changed one, unless it changed again since; dates SHALL be passed as phrases or ISO values and computed by code.

#### Scenario: Tools hidden while off
- **WHEN** the productivity module is off and a turn starts
- **THEN** the model request lists none of `tasks_now`, `tasks_list`, `task_add`, `task_update`

#### Scenario: What now through the agent
- **GIVEN** the module is on and next actions exist
- **WHEN** the model calls `tasks_now` with context "@телефон"
- **THEN** the tool result has the ranked actions with reasons

#### Scenario: Complete through the agent
- **WHEN** the model calls `task_update` with an item id and `done: true`
- **THEN** the item is `done` without an approval card and `action_done` says «Отметил сделанным» with undo
