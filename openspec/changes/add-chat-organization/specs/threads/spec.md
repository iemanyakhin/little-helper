## MODIFIED Requirements

### Requirement: Threads
The daemon SHALL create threads with a time-ordered unique id, an optional title (default: the first 60 characters of the first user message), creation and update timestamps, and a status (`idle`, `running` or `waiting_approval`). `GET /v1/threads` SHALL list threads that are neither archived nor deleted, pinned first, then by last update, newest first (filters: spec thread-organization); `GET /v1/threads/{id}` SHALL return one thread, or 404 when it does not exist or is deleted.

#### Scenario: Create and list
- **WHEN** a client creates two threads and posts a message to the first
- **THEN** listing returns the first thread before the second

#### Scenario: Unknown thread
- **WHEN** a client requests a thread id that does not exist
- **THEN** the response is 404 with error code `not_found`

#### Scenario: Waiting for approval
- **WHEN** a turn waits for the user's approval of a `write` tool call
- **THEN** `GET /v1/threads/{id}` shows status `waiting_approval`

### Requirement: Append-only event journal
Each thread SHALL have an ordered journal of events with a per-thread sequence number starting at 1, a timestamp and a type. Committed events SHALL never be modified or deleted through the API; the only removal SHALL be the purge of a thread the user deleted more than `threads.keep_deleted_days` days ago (spec thread-organization, «Soft delete and purge»).

#### Scenario: Successful turn journal
- **WHEN** a user message gets a complete answer "Привет" without tool use
- **THEN** the journal holds, in order, `user_message`, `turn_started`, `assistant_message` with text "Привет", `turn_finished` with usage

#### Scenario: Failed turn journal
- **WHEN** the model call fails with an `auth` error
- **THEN** the journal holds `user_message`, `turn_started`, `turn_failed` with class `auth`, and the thread returns to `idle`

#### Scenario: Tool events in history
- **WHEN** a later turn starts in a thread whose earlier turn used a tool
- **THEN** the model request contains the earlier tool call and its result in order
