## Why

Phase 3 (docs/plans/phase-3.md, item B4) continues the task cycle of the "Productivity and goals" module (concept §5.13, step 2 "Clarify"). B3 (`add-tasks-capture`) puts thoughts into the Inbox without a model; nothing yet turns an Inbox item into something the user can act on. For each item Little Helper should propose: is it actionable? If not: trash, reference or "Someday". If yes: one next physical action (with a verb), or a project with its first action; a context; a time estimate and energy; a due date computed by the temporal engine (B1), never by the model. The user accepts with one action, edits, or rejects; corrections are kept as examples for later suggestions.

## What Changes

- **Clarify pipeline** in the daemon: one structured-output model call per item (strict JSON schema: `kind`, `next_action`, `project`, `context`, `due_phrase`, `waiting_on`, `energy`, `estimate_min`, `reason`). The model only copies the time phrase out of the text; code resolves it with `lh-time` against the capture time (rules first, the existing temporal fallback for spans the rules do not cover). Ambiguous phrases keep candidates and a question; the answer can be remembered as a time rule so it is asked once.
- **Kinds** (neutral names): `action`, `project`, `waiting`, `someday`, `reference`, `trash`. Two-minute rule: an action estimated at ≤ 2 minutes is flagged `two_minute` and can be accepted as already done.
- **Suggestion cards**: a stored suggestion per Inbox item; accept (optionally with edits, or as done), reject; batch clarify over the Inbox and batch accept.
- **Storage minimal for B5** (migration `0005_tasks_clarify.sql`): `task_items` (status `next|waiting|someday|reference|done|trashed`, contexts, project, energy, estimate, due, waiting on, link to the Inbox item), `task_projects` (outcome, status), `clarify_suggestions`, `clarify_examples` (corrections). Accepting marks the Inbox item `processed` (or `trashed` for trash) in the same transaction.
- **Daemon API**: `POST /v1/inbox/{id}/clarify`, `POST /v1/inbox/{id}/accept`, `POST /v1/inbox/{id}/reject`, `POST /v1/inbox/clarify` (batch), `POST /v1/inbox/accept` (batch), `GET /v1/inbox/suggestions`, `GET /v1/tasks?status=`, `GET /v1/projects?status=`.
- **Model tools** scoped to the `productivity` module: `inbox_list` (read), `inbox_clarify` (read: computes and stores a suggestion), `inbox_process` (write: accept with optional edits, approved by the user).
- **CLI**: `lh inbox clarify [ID]...` (interactive card loop: accept / edit / reject / done now / skip / quit; `--json` prints the cards without changing anything), `lh inbox accept <id> [edits]`, `lh inbox reject <id>`.
- Setting `modules.productivity.clarify_model` (optional; default: `default_model`).

Out of scope: list screens and "what now" filters (B5), the Inbox screen in the desktop app (track A), reference items moved into memory or documents, recurring actions, calendar entries, executing two-minute actions by the agent itself, LoRA datasets from corrections (concept §5.7).

## Capabilities

### New Capabilities
- `tasks-clarify`: clarify pipeline, suggestion cards, accept/edit/reject, batches, task items and projects storage, correction examples, module gating, agent tools.
- `cli-clarify`: `lh inbox clarify`, `lh inbox accept`, `lh inbox reject`.

### Modified Capabilities
None (`tasks-capture` is still an open change; this change only sets Inbox statuses it already defines).

## Impact

`lhd`: new `clarify.rs`, `clarify_api.rs`, `tools/clarify.rs`, `store/tasks.rs`, migration 5; `temporal.rs` gets `resolve_text_at` (an explicit anchor); `inbox.rs` exposes the suggestion builder and event publishing; `settings.rs` gets `modules.productivity.clarify_model`. `lh-proto`: `tasks.rs` wire types. `lh-client`: clarify and list calls. `lh-cli`: `clarify.rs` and `inbox clarify|accept|reject`. No new dependencies.
