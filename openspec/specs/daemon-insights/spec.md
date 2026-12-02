# daemon-insights Specification

## Purpose
Daemon endpoints behind the Extended mode: model usage and cost, activity summary, the permissions view and the UI mode setting.

## Requirements

### Requirement: Usage report
`GET /v1/usage?days=N` (default 30, 1–366) SHALL return input and output tokens and the number of finished turns per model and per local day (the daemon's time zone) for turns finished in the last N days, with totals. Tokens SHALL come from the `usage` of `turn_finished` events and the model from the turn's `turn_started`.

#### Scenario: Tokens and cost per model
- **WHEN** two turns finished on `fake/a` with 1 000 and 3 000 input tokens and 500 output tokens each, one on `fake/b`, and `usage.prices` gives `fake/a` 2 USD input and 10 USD output per million
- **THEN** `fake/a` shows 2 turns, 4 000 input, 1 000 output tokens and cost 0.018, `fake/b` shows its tokens with cost `null`, and `fake/b` is listed as unpriced

#### Scenario: Old turns outside the window
- **WHEN** a turn finished 40 days ago and the report is requested with `days=30`
- **THEN** that turn is not counted

### Requirement: Usage cost
Cost SHALL be computed in code from `usage.prices` in `settings.yaml` (USD per million input and output tokens per model address) and SHALL be `null` for a model without a price; the usage report SHALL list the unpriced models, and totals and days SHALL sum the priced cost only (`null` when nothing was priced).

#### Scenario: Unpriced model
- **WHEN** a model has usage but no entry in `usage.prices`
- **THEN** its cost is `null` and it is listed in `unpriced`

#### Scenario: Invalid prices rejected
- **WHEN** a settings patch sets `usage.prices` for a model to a negative or non-numeric price
- **THEN** the patch is rejected with 400 `invalid_request` and the file is unchanged

### Requirement: Activity summary
`GET /v1/activity?limit=N` (default 50, max 500) SHALL return the most recent turns of all threads, newest first, each with the thread id and title, turn id, model, start and end time, status (`running`, `finished`, `failed`, `stopped`, `interrupted`), the failure class and message, the number of tool calls and approval requests, and tokens, all derived from the journal and the turns table. The trace of a turn SHALL be its events in the thread journal.

#### Scenario: Turns of all threads, newest first
- **WHEN** a turn with one tool call finished in thread A and later a turn failed in thread B
- **THEN** the activity lists B's turn first with status `failed` and its error class, then A's turn with status `finished`, one tool call and its tokens

### Requirement: Permissions view
`GET /v1/permissions` SHALL list every registered tool with its risk, whether it always asks, its module and part and whether it is active now, and every thread-wide approval in force (thread id and title, tool, when it was granted). The view SHALL be read-only: tool policies are not changed through it.

#### Scenario: Thread-wide approval listed
- **WHEN** the user answered `allow_thread` for `fs_write` in a thread
- **THEN** `GET /v1/permissions` lists that grant with the thread's title, and `fs_write` with risk `write`

### Requirement: UI mode setting
`settings.yaml` SHALL have `ui.mode` with the values `simple` (default) and `extended`; other values SHALL be rejected by the settings validation.

#### Scenario: Mode saved
- **WHEN** a settings patch sets `ui.mode` to `extended`
- **THEN** `GET /v1/settings` returns `ui.mode: extended` and a patch with `ui.mode: expert` is rejected with 400
