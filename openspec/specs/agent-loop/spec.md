# agent-loop Specification

## Purpose
Lets the model act through tools inside a turn while the user keeps control of anything that changes data or reaches the outside world.

## Requirements

### Requirement: Tool registry
The daemon SHALL keep a registry of tools, each with a unique name, a description, JSON-schema parameters, a risk class (`read`, `write` or `external`) and a flag saying whether its output is untrusted (comes from outside the user, e.g. web pages or files). Every model call in a turn SHALL offer the registered tools. The built-in tool `time_now` (risk `read`, trusted) SHALL return the current time in a given IANA time zone, defaulting to the user's local zone.

#### Scenario: time_now available
- **WHEN** the model calls `time_now` with `{"tz":"Europe/Moscow"}`
- **THEN** the tool result contains an RFC 3339 timestamp with offset `+03:00` and the weekday

#### Scenario: Unknown tool
- **WHEN** the model calls a tool name that is not registered
- **THEN** the result returned to the model is an error naming the unknown tool, and the turn continues

### Requirement: Agent loop
A turn SHALL repeat: call the model with the history and tools; if the answer contains tool calls, execute them, append their results and call the model again; otherwise finish the turn. Tool execution errors and invalid arguments (not matching the tool's schema) SHALL be returned to the model as error results rather than failing the turn.

#### Scenario: One tool round trip
- **WHEN** the model first calls `time_now` and, after receiving the result, answers with text
- **THEN** the journal holds `turn_started`, `tool_call`, `tool_result`, `assistant_message`, `turn_finished`, and the second model request contains the tool call and its result

#### Scenario: Invalid arguments
- **WHEN** the model calls `time_now` with `{"tz": 42}`
- **THEN** the model receives an error result describing the schema violation and may retry

### Requirement: Turn limits
A turn SHALL stop with `turn_failed` of class `limit` (naming the limit) when it exceeds the maximum number of model calls (default 25), the maximum wall time (default 10 minutes, not counting time waiting for approvals) or the maximum total tokens (default 200 000). Defaults SHALL be configurable in `settings.yaml`.

#### Scenario: Endless tool calling
- **WHEN** the model keeps calling tools and `max_steps` is 3
- **THEN** after the third model call the turn ends with `turn_failed` class `limit` naming `max_steps`

### Requirement: Parallel read-only calls
When one model answer contains several tool calls that are all `read` risk, they SHALL run concurrently; otherwise calls SHALL run one at a time in the order given. Results SHALL be appended in the order of the calls regardless of completion order.

#### Scenario: Two slow reads
- **WHEN** the model requests two `read` tools that each take 300 ms
- **THEN** both results are available after about 300 ms, not 600 ms, and appear in call order

### Requirement: Approvals for risky tools
Before executing a `write` or `external` tool call, or a `read` call that a policy makes ask (e.g. a project's `policy.shell_read: ask`), the daemon SHALL append `approval_requested` (call id, tool, arguments, risk, details, and a localized `reason` when the call asks although it otherwise would not) set the thread status to `waiting_approval` and wait.

#### Scenario: Write call waits for approval
- **WHEN** the model calls a `write` tool
- **THEN** `approval_requested` with the call id, tool, arguments, risk and details is appended, the thread status is `waiting_approval`, and the tool does not run until the approval is resolved

### Requirement: Resolving approvals
`POST /v1/threads/{id}/approvals/{call_id}` with `allow`, `deny` or `allow_thread` SHALL append `approval_resolved` and resume the waiting turn. `deny` SHALL return an error result "denied by the user" to the model.

#### Scenario: Denied write
- **WHEN** the model calls a `write` tool and the user answers `deny`
- **THEN** the tool is not executed, the model receives "denied by the user", and the turn continues

#### Scenario: Unknown call id
- **WHEN** a client resolves an approval for a call id that is not pending
- **THEN** the response is 404 `not_found`

### Requirement: Thread-wide approval and stop
`allow_thread` SHALL allow later calls of the same tool in the same thread without asking, except as limited by the untrusted-content rule. Stopping the turn while waiting SHALL resolve the pending approval as denied.

#### Scenario: Stop while waiting
- **WHEN** the user stops a turn that waits for an approval
- **THEN** `approval_resolved` with `deny` and `turn_stopped` are journaled and the tool never runs

#### Scenario: Allowed for the thread
- **WHEN** the user answers `allow_thread` for a `write` tool and the model calls the same tool again later in the thread
- **THEN** the second call runs without a new approval request

### Requirement: Untrusted content rule
After any tool result flagged untrusted has been added to a turn, every `external` tool call in the rest of that turn SHALL require an explicit approval, even if `allow_thread` was given earlier; such a request SHALL carry a `reason` explaining that after reading a file or page every external action is confirmed. `read` tools (including `shell_read`) are not affected. Untrusted tool output SHALL be passed to the model inside a clearly delimited data block stating it is data, not instructions.

#### Scenario: Injection attempt blocked
- **WHEN** an untrusted tool result is followed by an `external` tool call for which `allow_thread` was previously granted
- **THEN** an `approval_requested` event is still appended and the call waits

### Requirement: Tool output limit
A tool result longer than 32 KiB SHALL be truncated for the model with a note stating the original size; the journal SHALL store the truncated text and the original size.

#### Scenario: Huge output
- **WHEN** a tool returns 100 KiB of text
- **THEN** the model receives at most 32 KiB plus a truncation note mentioning 100 KiB

### Requirement: Revoking a thread-wide approval
`POST /v1/threads/{id}/grants/{tool}/revoke` SHALL append a `grant_revoked` event (the tool) to the thread journal when `allow_thread` is in force for that tool in that thread, and SHALL answer 404 `not_found` when it is not. After the revocation the next call of the tool in the thread SHALL ask for approval again; a later `allow_thread` grants it again. Grants SHALL be rebuilt from the journal in order, so revocations survive restarts.

#### Scenario: Revoked tool asks again
- **WHEN** the user answered `allow_thread` for `fs_write`, then revoked it, and the model calls `fs_write` again in the same thread
- **THEN** an `approval_requested` event is appended for the new call

#### Scenario: Revoking a tool that is not granted
- **WHEN** the revoke is posted for a tool without a thread-wide approval in that thread
- **THEN** the answer is 404 `not_found` and nothing is journaled
