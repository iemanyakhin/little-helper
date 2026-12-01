# threads Specification

## Purpose
Durable conversations owned by the daemon: an append-only event journal per thread that every client can read and follow live, and that later feeds memory.

## Requirements

### Requirement: Threads
The daemon SHALL create threads with a time-ordered unique id, an optional title (default: the first 60 characters of the first user message), creation and update timestamps, and a status (`idle`, `running` or `waiting_approval`). `GET /v1/threads` SHALL list threads by last update, newest first; `GET /v1/threads/{id}` SHALL return one thread or 404.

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
Each thread SHALL have an ordered journal of events with a per-thread sequence number starting at 1, a timestamp and a type. Committed events SHALL never be modified or deleted through the API.

#### Scenario: Successful turn journal
- **WHEN** a user message gets a complete answer "Привет" without tool use
- **THEN** the journal holds, in order, `user_message`, `turn_started`, `assistant_message` with text "Привет", `turn_finished` with usage

#### Scenario: Failed turn journal
- **WHEN** the model call fails with an `auth` error
- **THEN** the journal holds `user_message`, `turn_started`, `turn_failed` with class `auth`, and the thread returns to `idle`

#### Scenario: Tool events in history
- **WHEN** a later turn starts in a thread whose earlier turn used a tool
- **THEN** the model request contains the earlier tool call and its result in order

### Requirement: Event types
Journal event types SHALL be: `user_message`, `turn_started` (with model address), `assistant_message` (final text), `tool_call`, `tool_result`, `approval_requested`, `approval_resolved`, `steer_applied`, `memory_context` (ids of facts sent to the model), `temporal_fix` (weekday/date corrections applied to an answer), `turn_finished` (stop reason and token usage), `turn_failed` (error class and message), `turn_stopped`.

#### Scenario: Only known types
- **WHEN** a client reads a thread's events
- **THEN** every event's type is one of the listed types

### Requirement: Posting a message starts a turn
`POST /v1/threads/{id}/messages` with `text` and an optional `model` SHALL append a `user_message` and start a turn using the given model or the `default_model` setting. The response SHALL return the user message's sequence number without waiting for the answer. The model SHALL receive the thread's prior user and assistant messages as conversation history.

#### Scenario: History is sent
- **WHEN** a thread already has a question and an answer and the user posts a follow-up
- **THEN** the model request contains the earlier question and answer before the follow-up

#### Scenario: No model configured
- **WHEN** no `model` is given and `default_model` is not set
- **THEN** the request fails with 400 `invalid_request` explaining how to set `default_model`, and nothing is appended

### Requirement: One active turn per thread
Only one turn SHALL run per thread at a time. A message posted while a turn runs SHALL be appended as `user_message` and delivered into the running turn (steering) before its next model call, recorded by a `steer_applied` event; if the running turn ends before that point, the message SHALL start the next turn.

#### Scenario: Steering during tool use
- **WHEN** the user posts "используй UTC" while the turn is executing a tool
- **THEN** the next model call of the same turn contains that message after the tool result, and `steer_applied` is journaled

#### Scenario: Queued follow-up
- **WHEN** the user posts a second message while the model is streaming its final answer without tool calls
- **THEN** the current turn finishes normally and the second message starts the next turn, which sees the first answer in its history

### Requirement: Reading and following events
`GET /v1/threads/{id}/events?after=<seq>` SHALL return committed events with a larger sequence number. `GET /v1/threads/{id}/stream?after=<seq>` SHALL send, as server-sent events, the committed events after `seq` and then new events as they happen, including ephemeral `text_delta` events (not stored) while a turn streams.

#### Scenario: Live deltas then commit
- **WHEN** a client follows the stream while an answer is generated in two chunks
- **THEN** it receives `turn_started`, two `text_delta` events, then `assistant_message` and `turn_finished`

#### Scenario: Reconnect without gaps
- **WHEN** a client disconnects after receiving seq 3 and reconnects with `after=3`
- **THEN** it receives every committed event with seq > 3 exactly once

### Requirement: Stopping a turn
`POST /v1/threads/{id}/stop` SHALL cancel the running turn, append `turn_stopped` (keeping already generated text as a partial `assistant_message` if any) and return the thread to `idle`; queued messages SHALL NOT start until the user posts again or resumes. Stopping an idle thread SHALL succeed without changes.

#### Scenario: Stop mid-answer
- **WHEN** the user stops a turn after one text chunk "При"
- **THEN** the journal ends with `assistant_message` "При" marked partial and `turn_stopped`

### Requirement: Durability across restarts
The journal SHALL be stored in SQLite in the data directory and survive daemon restarts. A turn that was running when the daemon stopped SHALL be closed on next start with `turn_failed` of class `interrupted`.

#### Scenario: Restart during a turn
- **WHEN** the daemon is killed while a turn is running and started again
- **THEN** the thread is `idle` and its journal ends with `turn_failed` class `interrupted`

### Requirement: Default model setting
The daemon SHALL read `default_model` (a model address such as `chatgpt/gpt-6-luna`) from `settings.yaml` in the config directory at start and whenever the file changes.

#### Scenario: Setting picked up without restart
- **WHEN** `settings.yaml` is edited to set `default_model` while the daemon runs
- **THEN** the next message without an explicit model uses the new default
