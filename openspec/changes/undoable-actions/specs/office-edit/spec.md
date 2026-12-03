## ADDED Requirements

### Requirement: Undo an office edit from the chat
An approved `office_edit` SHALL report «Изменил документ <name>» with undo (spec agent-loop, «Undo»); undo SHALL restore the previous version like `lh office undo`, and SHALL answer `undo_conflict` when the file changed after the edit.

#### Scenario: Office edit undone from the chat
- **WHEN** the user approves an `office_edit` of a workbook and then undoes the action
- **THEN** the workbook has its previous bytes and the version is marked undone
