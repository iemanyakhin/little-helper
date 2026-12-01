## MODIFIED Requirements

### Requirement: One active turn per thread
Only one turn SHALL run per thread at a time. A message posted while a turn runs SHALL be appended as `user_message` and delivered into the running turn (steering) before its next model call, recorded by a `steer_applied` event; if the running turn ends before that point, the message SHALL start the next turn.

#### Scenario: Steering during tool use
- **WHEN** the user posts "используй UTC" while the turn is executing a tool
- **THEN** the next model call of the same turn contains that message after the tool result, and `steer_applied` is journaled

#### Scenario: Queued follow-up
- **WHEN** the user posts a second message while the model is streaming its final answer without tool calls
- **THEN** the current turn finishes normally and the second message starts the next turn, which sees the first answer in its history

### Requirement: Append-only event journal
Each thread SHALL have an ordered journal of events with a per-thread sequence number starting at 1, a timestamp and a type: `user_message`, `turn_started` (with model address), `assistant_message` (final text), `tool_call`, `tool_result`, `approval_requested`, `approval_resolved`, `steer_applied`, `turn_finished` (stop reason and token usage), `turn_failed` (error class and message), `turn_stopped`. Committed events SHALL never be modified or deleted through the API. Thread status is `idle`, `running` or `waiting_approval`.

#### Scenario: Successful turn journal
- **WHEN** a user message gets a complete answer "Привет" without tool use
- **THEN** the journal holds, in order, `user_message`, `turn_started`, `assistant_message` with text "Привет", `turn_finished` with usage

#### Scenario: Failed turn journal
- **WHEN** the model call fails with an `auth` error
- **THEN** the journal holds `user_message`, `turn_started`, `turn_failed` with class `auth`, and the thread returns to `idle`

#### Scenario: Tool events in history
- **WHEN** a later turn starts in a thread whose earlier turn used a tool
- **THEN** the model request contains the earlier tool call and its result in order
