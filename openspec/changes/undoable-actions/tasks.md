## 1. Daemon

- [x] 1.1 lh-proto: `Decision::AllowProject`, `ApprovalRequested.batch|project`, `EventKind::ActionDone|ActionUndone`, `UndoEntry`, `UndoList`, `ProjectGrant(s)`, feature `undo`
- [x] 1.2 Migration 0017 `undo_log`, `project_grants`; store `insert_undo`, `get_undo`, `list_undo`, `mark_undone`, `purge_undo`, project grants
- [x] 1.3 `undo.rs`: `UndoOp`, `DoneSink`, `Reverter` (inbox, tasks, reminders, goals, people, memory, office versions), `explicit_memory_request`; `Tasks::restore|delete_unchanged`, `Goals::revert_checkin`
- [x] 1.4 Tools: `without_asking` + summaries/inverses in `inbox_add`, `task_add`, `task_update`, `reminder_add`, `goal_checkin`, `interaction_add`, `memory_remember` (explicit / suggestion / duplicate), `memory_forget`, `office_edit`
- [x] 1.5 Runner: plan → one batched request → run in order; `allow_project`; untrusted rule inside a batch; `action_done`; history note for undone actions
- [x] 1.6 API `GET /v1/undo`, `POST /v1/undo/{id}`, `GET|DELETE /v1/workspaces/{id}/grants[/{tool}]`; error codes `undo_expired`, `already_undone`, `undo_conflict`
- [x] 1.7 Tests `crates/lhd/tests/undo.rs` (one per scenario) and unit tests in `undo.rs`; existing tests follow the new approval rules

## 2. CLI

- [x] 2.1 `lh undo [ID] [--thread] [--json]`, `lh chat` done lines, approval prompt and `lh approve … allow-project`

## 3. Checks

- [x] 3.1 `cargo fmt`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test` per crate, `openspec validate --all --strict`
- [ ] 3.2 Live check by the user after `lh service update`: «Встретил Ивана, напомни в пятницу ему написать и добавь задачу» gives no card and one line per action; «Отменить» removes them

## 4. Desktop app (UX P1 PR, 2026-12-03)

- [x] 4.1 Tauri commands `undo_action`, `undo_list`, `project_grants`, `revoke_project_grant`; `lh_client::Daemon::delete_empty`
- [x] 4.2 Stream: `done` entries, `action_undone`, `batch`/`project` on approvals, decision `allow_project`
- [x] 4.3 Chat: `DoneLines` («Отменить», «Отменить всё»), toast when the chat is not visible, `BatchCard`, «Разрешать в этом проекте» on single cards
- [x] 4.4 Permissions: project grants with «Отозвать»
- [x] 4.5 Tests: stream.test (done entries, batch), ux-p1.test (`done_lines_undo`, `office_edit_undo_button`, `batched_approval_card`, `batched_approval_one_by_one`, `project_grants_listed_and_revoked`)
