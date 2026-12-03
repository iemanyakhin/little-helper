## MODIFIED Requirements

### Requirement: Approvals for risky tools
Before executing a `write` or `external` tool call, or a `read` call that a policy makes ask (e.g. a project's `policy.shell_read: ask`), the daemon SHALL append `approval_requested` (call id, tool, arguments, risk, details, and a localized `reason` when the call asks although it otherwise would not) set the thread status to `waiting_approval` and wait. A `write` tool that declares it runs without asking (groups A and B of change undoable-actions) SHALL run at once instead, unless it always asks or a policy makes it ask. When several calls of one model answer must ask, every request SHALL be appended before the daemon waits and SHALL carry the same `batch {id, size}`; each answer SHALL be journaled as it arrives and the calls SHALL run in call order once all are answered. When the thread belongs to a workspace project, the requests SHALL carry the project name in `project`.

#### Scenario: Write call waits for approval
- **WHEN** the model calls a `write` tool
- **THEN** `approval_requested` with the call id, tool, arguments, risk and details is appended, the thread status is `waiting_approval`, and the tool does not run until the approval is resolved

#### Scenario: Several asking calls make one card
- **WHEN** one model answer calls two `write` tools that ask and one undoable tool
- **THEN** the undoable tool does not ask, two `approval_requested` events with the same batch id and size 2 are appended before any of the asking tools runs, and after both answers the calls run in call order

### Requirement: Thread-wide approval and stop
`allow_thread` SHALL allow later calls of the same tool in the same thread without asking, except as limited by the untrusted-content rule. `allow_project` SHALL store a grant for the tool in the thread's workspace project that allows later calls in every conversation of that project, with the same limit; in a thread without a project it SHALL count as `allow_thread`. Stopping the turn while waiting SHALL resolve every pending approval as denied.

#### Scenario: Stop while waiting
- **WHEN** the user stops a turn that waits for an approval
- **THEN** `approval_resolved` with `deny` and `turn_stopped` are journaled and the tool never runs

#### Scenario: Allowed for the thread
- **WHEN** the user answers `allow_thread` for a `write` tool and the model calls the same tool again later in the thread
- **THEN** the second call runs without a new approval request

#### Scenario: Allowed in the project
- **WHEN** the user answers `allow_project` in a thread of project P and the model calls the same tool in another thread of P
- **THEN** that call runs without asking, `GET /v1/workspaces/P/grants` lists the tool, and after `DELETE /v1/workspaces/P/grants/<tool>` it asks again

## ADDED Requirements

### Requirement: Undoable actions
A call that changed the user's data and reported what it did SHALL be followed by an `action_done` event (call id, tool, localized one-line `summary`, and while it can be undone `undo_id` and `expires_at`). Its inverse operation SHALL be stored for 60 minutes. Calls that ran without a card SHALL be the Inbox, task, reminder, goal check-in and interaction tools, and the memory tools after an explicit request.

#### Scenario: Undoable action runs without a card
- **WHEN** the model calls `inbox_add`, `task_add` and `reminder_add` in one answer
- **THEN** no `approval_requested` is appended, all three run, and three `action_done` events carry an `undo_id` and an `expires_at` one hour later

### Requirement: Undo
`POST /v1/undo/{id}` SHALL run the stored inverse of an action, mark it undone, append `action_undone` to its thread and return the entry. It SHALL answer 409 `already_undone`, `undo_expired` or `undo_conflict` (the data changed after the action) when it cannot. `GET /v1/undo` SHALL list entries newest first, filtered by `thread_id`. The model SHALL learn about undone actions with the next user message.

#### Scenario: Undo removes what the action added
- **WHEN** the user undoes `inbox_add`, `task_add` and `reminder_add` actions
- **THEN** the Inbox item and the task are gone, the reminder is cancelled, the thread has `action_undone` events, and a second undo answers 409 `already_undone`

#### Scenario: Undo restores a changed task
- **WHEN** `task_update` completed a task and the user undoes it
- **THEN** the task is back in its list with its previous status

#### Scenario: Undo refuses after a later change
- **WHEN** a task added by `task_add` was renamed afterwards and the user undoes the action
- **THEN** the answer is 409 `undo_conflict` and the task stays

#### Scenario: Undo window
- **WHEN** the user undoes an action after its `expires_at`
- **THEN** the answer is 409 `undo_expired` and nothing changes

#### Scenario: The model hears about the undo
- **WHEN** the user undoes an action and writes the next message
- **THEN** the model request's last user message starts with a note naming the undone action

#### Scenario: Untrusted content still asks inside a batch
- **WHEN** one model answer reads an untrusted page and then calls an `external` tool that was allowed for the thread
- **THEN** the external call asks with the untrusted-content reason before it runs
