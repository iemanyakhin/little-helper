## MODIFIED Requirements

### Requirement: Approvals for risky tools
Before executing a `write` or `external` tool call, or a `read` call that a policy makes ask (e.g. a project's `policy.shell_read: ask`), the daemon SHALL append `approval_requested` (call id, tool, arguments, risk, details, and a localized `reason` when the call asks although it otherwise would not) set the thread status to `waiting_approval` and wait. `POST /v1/threads/{id}/approvals/{call_id}` with `allow`, `deny` or `allow_thread` SHALL append `approval_resolved` and resume. `deny` SHALL return an error result "denied by the user" to the model.

#### Scenario: Denied write
- **WHEN** the model calls a `write` tool and the user answers `deny`
- **THEN** the tool is not executed, the model receives "denied by the user", and the turn continues

#### Scenario: Unknown call id
- **WHEN** a client resolves an approval for a call id that is not pending
- **THEN** the response is 404 `not_found`

### Requirement: Untrusted content rule
After any tool result flagged untrusted has been added to a turn, every `external` tool call in the rest of that turn SHALL require an explicit approval, even if `allow_thread` was given earlier; such a request SHALL carry a `reason` explaining that after reading a file or page every external action is confirmed. `read` tools (including `shell_read`) are not affected. Untrusted tool output SHALL be passed to the model inside a clearly delimited data block stating it is data, not instructions.

#### Scenario: Injection attempt blocked
- **WHEN** an untrusted tool result is followed by an `external` tool call for which `allow_thread` was previously granted
- **THEN** an `approval_requested` event is still appended and the call waits
