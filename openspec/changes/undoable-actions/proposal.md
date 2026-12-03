## Why

UX research (`docs/design/ux-research-2026-12.md` §6, H8, P1-2, P1-5, P1-8) counted 8–11 approval cards in a typical morning: every `write` tool asks on every call, although most of them change only the user's own local lists and are easy to reverse. The approved prototypes v2 (`docs/design/prototypes-v2/chat.html`) replace those cards by a line «Сделано · Отменить» (like Gmail «Отменить отправку» and Things), batch the remaining questions of one step into one card «Разрешить все (n)», and offer «Разрешать в этом проекте» instead of the git word «ветка». Undo must be real: the daemon keeps the inverse of every such action for a while.

## What Changes

- **Group A and B tools run without a card** (`inbox_add`, `task_add`, `task_update`, `reminder_add`, `goal_checkin`, `interaction_add`; `memory_remember` and `memory_forget` after an explicit «запомни»/«забудь» in the user's message). Each call leaves a localized one-line summary and an inverse operation; the runner journals `action_done` (summary, `undo_id`, `expires_at`) and stores the inverse in `undo_log` (migration 0017) for 60 minutes.
- **`memory_remember` without an explicit request** stores a suggestion («Предложено запомнить») instead of a fact; a duplicate is reported («Уже помню: …») before anything is stored or asked.
- **Undo**: `GET /v1/undo[?thread_id]`, `POST /v1/undo/{id}` runs the inverse (delete the new item, restore the previous task state, cancel the reminder, remove the check-in and restore the key result, delete the interaction, erase the new fact, reject the suggestion, bring back a forgotten fact, restore the previous office version) and journals `action_undone`; 409 `undo_expired`, `already_undone`, `undo_conflict` (the data changed since). The next user message tells the model what was undone. An approved `office_edit` also gets «Отменить» (P1-8).
- **One card per step**: calls of one model answer that must ask are requested together; their `approval_requested` events share `batch {id, size}` and each answer is journaled as it comes.
- **«Разрешать в этом проекте»**: decision `allow_project` stores a project grant (table `project_grants`) used by every conversation of the thread's workspace project; `approval_requested.project` names the project when it is offered; `GET /v1/workspaces/{id}/grants`, `DELETE /v1/workspaces/{id}/grants/{tool}`. Without a project it counts as `allow_thread`.
- Safety rules stay: `external` tools (`shell_run`, MCP) ask, the untrusted-content rule asks even after grants (also for an external call later in the same batch), `settings_change` always asks, `fs_*`, `project_create`, `inbox_process`, `goal_reflect`, `office_edit` keep asking (batched).
- **CLI**: `lh undo [ID] [--thread T] [--json]`; `lh chat` prints «✓ summary · undo: lh undo <id>»; approval prompt «allow in this [c]onversation / [p]roject»; `lh approve … allow-project`.
- Feature `undo` in `/v1/health`.

## Capabilities

### Modified Capabilities
- `agent-loop`: approvals skip groups A/B, batch per step, project grants, `action_done`/`action_undone`, undo endpoints.
- `tasks-capture`, `tasks-lists`, `reminders`, `goals`, `people`: their write tools run without a card and can be undone.
- `memory-facts`: explicit remember/forget without a card, suggestions otherwise, duplicate first.
- `office-edit`: an approved edit can be undone from the chat.
- `cli-chat`: `lh undo`, new approval choices.

## Impact

`crates/lhd` (threads runner, tools, `undo.rs`, `undo_api.rs`, store migration 0017, tasks/goals revert helpers), `crates/lh-proto` (`Decision::AllowProject`, `ApprovalBatch`, `ActionDone`, `ActionUndone`, `UndoEntry`, `ProjectGrant`, feature `undo`), `crates/lh-core` (texts `done.*`, error codes), `crates/lh-cli`. Desktop UI and Telegram follow in their own changes (nav-v2 / telegram-ux-p1). Older apps ignore the new events.
