## MODIFIED Requirements

### Requirement: Agent capture tool
The tool `inbox_add {text}` SHALL belong to the `productivity` module, so it is offered to the model only while the module is on. It SHALL have risk `write`, run without an approval card and report «Записал во «Входящие»: …» with undo (spec agent-loop, «Undoable actions»), and SHALL store the item with source channel `thread` and the thread id as reference. Undo SHALL delete the item while it is still unprocessed.

#### Scenario: Tool hidden while off
- **WHEN** the productivity module is off and a turn starts
- **THEN** the model request does not list `inbox_add`

#### Scenario: Tool adds an approved item
- **GIVEN** the productivity module is on
- **WHEN** the model calls `inbox_add` with "позвонить Олегу насчёт договора"
- **THEN** the Inbox has the item with channel `thread` and the thread id as reference, without an approval card, and `action_done` offers undo
