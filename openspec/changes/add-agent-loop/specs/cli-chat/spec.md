## ADDED Requirements

### Requirement: Tool activity display
`lh chat` SHALL print each tool call (tool name and compact arguments) and its result status (ok or error, duration) to stderr as they happen, keeping the answer text on stdout.

#### Scenario: Tool call shown
- **WHEN** the model calls `time_now` during `lh chat`
- **THEN** stderr shows a line with `time_now` and then `ok`, while stdout contains only the answer

### Requirement: Interactive approvals
When `lh chat` runs in a terminal and an `approval_requested` event arrives, it SHALL show the tool, risk and arguments and ask `allow / deny / allow for this thread`; the answer SHALL be sent to the approvals endpoint. Without a terminal it SHALL print the thread and call ids with the `lh approve` command to run and keep waiting. `lh approve <thread> <call_id> allow|deny|allow-thread` SHALL resolve a pending approval.

#### Scenario: Approve from another terminal
- **WHEN** `lh chat` runs without a terminal and waits for approval, and the user runs `lh approve <thread> <call> allow`
- **THEN** the tool runs and `lh chat` continues to the final answer
