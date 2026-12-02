## Why

Phase 3 (docs/plans/phase-3.md, item B3) starts the task cycle of the "Productivity and goals" module (concept §5.13, step 1 "Capture"): a thought thrown at Little Helper must land in the Inbox at once (< 100 ms), offline, with no language model on the path; clarification comes later and asynchronously (B4). Today there is nowhere to put such a thought except a chat thread or a memory fact.

## What Changes

- Inbox storage in `lh.db` (migration `0004_inbox.sql`): one row per captured item with raw text, source (channel and reference), status (`inbox`, `processed`, `trashed`), created/updated time, attachment references and a suggested date. Attachment files are copied into `modules/productivity/inbox/<item-id>/` in the data directory.
- Time phrases in the captured text ("до пятницы", "завтра в 10") are parsed by the existing `lh-time` rules and resolved against the moment of capture into a **suggested date only**; the raw text is kept. No model call: spans the rules do not cover are recorded for clarification (B4).
- Daemon API: `POST /v1/inbox` (text and base64 attachments in one request), `GET /v1/inbox?status=`, `GET|PATCH|DELETE /v1/inbox/{id}`, `GET /v1/inbox/events` (SSE `inbox_changed`).
- Model tool `inbox_add {text}` (risk `write`), scoped to the `productivity` module: offered only while the module is on.
- CLI: `lh capture "text"`, text from stdin, `--file <path>` (repeatable) attachments; `lh inbox list|show|rm`.
- Capture over the API and the CLI works whatever the module state: items captured while the module is off are kept and appear in the Inbox when it is turned on (design §1).

Out of scope (tasks left open in `tasks.md`): the global hotkey ⌥⇧Space and the capture window in the desktop app (needs the new design system, track A); the Telegram bot (needs the user's bot token, `lh secret set telegram`); clarification of items and turning them into actions (B4); an Inbox screen; capture from mail or the share sheet; voice; downloading attachments over the API; a `lh-tasks` crate (design §6).

## Capabilities

### New Capabilities
- `tasks-capture`: Inbox storage, capture API with attachments, suggested dates by rules, change events, `inbox_add` tool gated by the module.
- `cli-capture`: `lh capture` and `lh inbox` commands.

### Modified Capabilities
None. `module-registry` already says module tools follow module state and disabling keeps data; this change adds the first real module tool and data.

## Impact

`lhd`: new `inbox.rs` (store calls, suggestion, attachments, events), `inbox_api.rs`, `tools/inbox.rs`; `store.rs` gets migration 4 and inbox queries; `Daemon` holds the inbox and registers `inbox_add` with `Registry::with_in("productivity", None, …)`. `lh-proto`: `InboxItem`, `NewInboxItem`, `InboxPatch`, `InboxList`, `InboxChanged`, `SuggestedDate`. `lh-client`: inbox calls. `lh-cli`: `capture` and `inbox` commands. Dependency: `base64` (already in the workspace) for `lhd` and `lh-cli`.
