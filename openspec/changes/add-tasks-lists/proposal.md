## Why

Phase 3 (docs/plans/phase-3.md, item B5) continues the task cycle of the "Productivity and goals" module (concept §5.13, steps 3 "Organize" and 5 "Engage"). B4 (`add-tasks-clarify`) turns Inbox items into task items and projects, but the user cannot yet see them as lists, finish them, park them or ask "what should I do now?". Concept §5.13: next actions by context (`@компьютер`, `@телефон`, `@дом`, `@город`, `@разговор-<имя>`), projects as desired outcomes that always have at least one next action (a project without one is "stalled" and must be visible), a "Waiting for" list with follow-up dates, a "Someday/maybe" list, and a "what now" filter by context, available time and energy, sorted by due dates and age.

## What Changes

- **Storage** (migration `0006_tasks_lists.sql`): `task_items.defer_until` (an item is hidden from next actions until then) and `task_projects.completed_at`.
- **Task item operations**: create (with an optional project by outcome, due date and defer date given as an ISO date or a phrase resolved by `lh-time` against the current time, never by a model), read, edit, delete, complete, defer, move between lists (`next`, `waiting`, `someday`, `reference`, `trashed`; done items reopen).
- **Project operations**: create (optionally with the first action), read with its items, edit (outcome, status `active|someday|dropped`), complete (refused while it has open items unless forced), delete (items stay, unlinked).
- **List views**: next actions grouped by context, projects with counts and a `stalled` flag (active, no next action), waiting with follow-up dates and an `overdue` flag, someday items and projects.
- **"What now" ranking in code**: candidates are non-deferred next actions; filters by context, available minutes and energy; order by urgency (overdue, due today, due within 3 days), due date, then age; each result carries its reasons; the answer lists stalled projects.
- **Change events**: `GET /v1/tasks/events` (SSE `tasks_changed`), also sent when clarify accept creates items.
- **Daemon API**: `POST /v1/tasks`, `GET|PATCH|DELETE /v1/tasks/{id}`, `POST /v1/tasks/{id}/complete|defer|move`, `POST /v1/projects`, `GET|PATCH|DELETE /v1/projects/{id}`, `POST /v1/projects/{id}/complete`, `GET /v1/lists/next|projects|waiting|someday`, `GET /v1/now`, `GET /v1/tasks/events`; `GET /v1/tasks` gains `context` and `project_id` filters.
- **Model tools** scoped to the `productivity` module: `tasks_now` and `tasks_list` (read), `task_add` and `task_update` (write, approved by the user).
- **CLI**: `lh actions [--context @x] [--time 15m] [--energy low] [--now] [--deferred] [--limit N] [--json]`, `lh projects [--all]`, `lh waiting`, `lh someday`, `lh done <id>`.

Out of scope: available time taken from the calendar (B6 reads the calendar; B7 combines them), importance/priority fields, areas of responsibility, recurring actions, follow-up drafts for waiting items, the weekly review, list screens in the desktop app (track A), Markdown export of the lists, moving the task code into an `lh-tasks` crate (kept in `lhd` while other changes edit `Cargo.lock`).

## Capabilities

### New Capabilities
- `tasks-lists`: task item and project operations, list views, stalled projects, "what now" ranking, change events, module gating, agent tools.
- `cli-tasks`: `lh actions`, `lh projects`, `lh waiting`, `lh someday`, `lh done`.

### Modified Capabilities
None (`tasks-clarify` is still an open change; accept additionally publishes `tasks_changed`, described here).

## Impact

`lhd`: new `tasks.rs` (service, events), `lists.rs` (pure ranking and views), `tasks_api.rs`, `tools/tasks.rs`; `store/tasks.rs` gains item/project queries and writes; migration 6; `clarify_api.rs` hands `GET /v1/tasks|projects` to `tasks_api.rs`; `clarify.rs` publishes `tasks_changed`. `lh-proto`: list, ranking and request types; `TaskItem.defer_until`, `Project.completed_at`. `lh-client`: list and task calls. `lh-cli`: `tasks.rs` and five commands. No new dependencies.
