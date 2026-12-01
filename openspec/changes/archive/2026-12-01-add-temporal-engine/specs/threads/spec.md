## MODIFIED Requirements

### Requirement: Event types
Journal event types SHALL be: `user_message`, `turn_started` (with model address), `assistant_message` (final text), `tool_call`, `tool_result`, `approval_requested`, `approval_resolved`, `steer_applied`, `memory_context` (ids of facts sent to the model), `temporal_fix` (weekday/date corrections applied to an answer), `turn_finished` (stop reason and token usage), `turn_failed` (error class and message), `turn_stopped`.

#### Scenario: Only known types
- **WHEN** a client reads a thread's events
- **THEN** every event's type is one of the listed types
