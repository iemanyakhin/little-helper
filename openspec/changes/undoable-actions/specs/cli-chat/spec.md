## ADDED Requirements

### Requirement: Undo from the terminal
`lh undo` SHALL list recent undoable actions (id, summary, until when or «undone»; `--thread`, `--json`), and `lh undo <id>` SHALL undo one and print «undone: <summary>», with the human error text for 409 answers. `lh chat` SHALL print each `action_done` as «✓ <summary> · undo: lh undo <id>». The approval prompt SHALL offer allow, deny, allow in this conversation and, in a project, allow in this project; `lh approve` SHALL accept `allow-project`.

#### Scenario: Undo from the terminal
- **WHEN** a chat turn added a task without a card and the user runs `lh undo` and then `lh undo <id>`
- **THEN** the list shows the task line with its id, and the second command prints «undone: …» and the task is gone
