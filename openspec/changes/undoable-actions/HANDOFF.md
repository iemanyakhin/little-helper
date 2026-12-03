# Handoff: UX P1 (branch `ux/p1`, worktree `~/Projects/lh-wt-p1` on the Air) — 2026-12-03 17:40 MSK

Brief: P1-1…P1-8 of `docs/design/ux-research-2026-12.md` §11 following `docs/design/prototypes-v2`, plus the chat-organization review fixes. Plan: PR 1 = daemon/CLI/Telegram (this commit), PR 2 = desktop UI. No PR opened yet.

## Done (backend, committed)

- **undoable-actions** (P1-2, P1-5 backend, P1-8 backend) — `openspec/changes/undoable-actions/` (proposal, design, specs, tasks):
  - lh-proto: `Decision::AllowProject`, `ApprovalRequested.batch|project`, `EventKind::ActionDone|ActionUndone`, `UndoEntry`, `UndoList`, `ProjectGrant(s)`, feature `undo`.
  - lhd: `src/undo.rs` (UndoOp, DoneSink, Reverter, `explicit_memory_request`), `src/undo_api.rs` (`GET /v1/undo`, `POST /v1/undo/{id}`, `GET|DELETE /v1/workspaces/{id}/grants[/{tool}]`), migration `0017_undo.sql`, `store/undo.rs`; runner in `threads.rs` (plan → one batched request per model step → run in order; `allow_project`; untrusted rule re-checked inside a batch; `action_done`; history note «[The user undid this action: …]»); `Tool::without_asking` on inbox_add, task_add, task_update, reminder_add, goal_checkin, interaction_add, memory_remember (explicit → fact, else suggestion; duplicate → «Уже помню»), memory_forget (explicit only); office_edit reports undo; `Tasks::restore|delete_unchanged`, `Goals::revert_checkin`.
  - lh-core: texts `done.*`, error codes `already_undone`, `undo_expired`, `undo_conflict`; UI catalog regenerated.
  - CLI: `lh undo [ID] [--thread] [--json]`, done lines in `lh chat`, prompt «allow in this [c]onversation / [p]roject», `lh approve … allow-project`.
  - Tests: `crates/lhd/tests/undo.rs` (11 tests, one per agent-loop/memory scenario), office_edit `office_edit_undone_from_the_chat`, updated inbox/lists/goals/people/memory/acceptance_fixes/composer/workspaces/http tests.
- **telegram-ux-p1** (P1-7) — `openspec/changes/telegram-ux-p1/`: setMyCommands at polling start, greeting with «? что у меня завтра», «Это вопрос — ответить» button on question-like captures (`q:<item>`), «Разрешать сегодня», «✓ summary · Отменить» (`u:<undo id>`). Tests in `tests/telegram_chat.rs` + unit tests.

## Verified on the Air

`cargo clippy --workspace --all-targets -D warnings` clean, `openspec validate --all --strict`. Tests passed: lhd lib (191), lhd tests undo, acceptance_fixes, composer, goals, http, inbox, lists, memory, people, telegram, telegram_chat, workspaces, agent, office_edit; lh-core; lh-cli `chat`. **Not run since the change**: the other lhd/lh-cli test targets (they passed before the approval change; run `cargo test --workspace` on the Pro). Known failing: none known.

## Left (PR 2 = desktop UI, nothing started)

- P1-1 nav v2: Simple 6 items (Сегодня, Входящие, Чат, Проекты, Цели, Память with tabs «Факты · Люди · Предложено запомнить»); Extended adds one «Система» item with tabs (Журнал работы, Модели и расход, Разрешения, Навыки и подключения, Доступ других ассистентов, Поиск по памяти: отладка); all old routes stay and stay in ⌘K (`apps/desktop/ui/src/app/App.tsx`, `route.ts`, `commands.ts`, `palette.tsx`). «Дела» from Today («Все дела»), «Итоги недели» card on Today. Playwright nav snapshots both themes + axe.
- P1-2 UI: render `action_done` as «Сделано · Отменить» lines/toast (10 s) calling `POST /v1/undo/{id}` (Tauri command needed in `apps/desktop/src-tauri`), «Отменить всё» per turn; group `approval_requested` by `batch.id` into one card «Разрешить все (n)» / one by one; button «Разрешать в этом проекте» when `project` is set (decision `allow_project`); Permissions page: project grants list + revoke.
- P1-3 renames (§2.4) in UI strings (`src/strings.ts`: «ветка» → «разговор», «Обзор» → «Итоги недели», «Расширения» → «Навыки и подключения», «Журнал MCP» → «Доступ других ассистентов», «Отладка памяти» → «Поиск по памяти: отладка», «Забыть/Стереть» → «Больше не учитывать» / «Удалить навсегда…», «Предложено» → «Предложено запомнить», «Добавить взаимодействие» → «Записать встречу или разговор»). CLI/Telegram «ветка» already done.
- P1-4 «Записать мысль…» field on Inbox (POST /v1/inbox capture) + «Записать: …» in ⌘K.
- P1-5 UI: Memory one primary button «Исправить» + «…» menu; toast after «запомни» comes from `action_done`.
- P1-6 People: suggestions as a banner; person page read-first, edit by button; «Подготовиться к встрече» — needs a daemon endpoint too (e.g. `GET /v1/people/{ref}/prepare`: next calendar meeting with the person, last interactions, facts, open waiting items computed by code; the model only phrases it) — not started.
- Chat-organization review: drop the composer outcome picker (keep the header chip; outcomes selectable inside the project picker); ⌘N inside a project chat inherits the project.
- After UI: Vitest, Playwright (CI), PR per part (merge origin/main first), CI green, merge; archive changes after acceptance.

## How to run the checks

```sh
export PATH="$HOME/.cargo/bin:$PATH" CARGO_BUILD_JOBS=4 CARGO_PROFILE_DEV_DEBUG=0 LH_SECRET_STORE=memory
cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings
cargo test -p lhd   # then -p lh-cli, -p lh-core, … (per crate on the 8 GB Air; whole workspace on the Pro)
openspec validate --all --strict
cd apps/desktop/ui && npm ci && npm run lint && npm test && npm run build
```
UI catalog after text changes: `LH_UPDATE_UI_CATALOG=1 cargo test -p lh-core ui_catalog`.
Disk on the Air: a full lhd test build is ~30 GB in `~/.cargo/build-shared`; delete test executables after each run.

## Update 2026-12-03 evening (MBP): PR 2 done in the same branch

Desktop UI for P1-1…P1-6, P1-8 and the chat-organization review fixes, plus `POST /v1/people/{ref}/prepare`. New changes: nav-v2, renames-p1, quick-capture-field, memory-ux-p1, people-ux-p1 (and `undoable-actions/specs/desktop-app`). Open: «Подготовиться» on Today's meetings, README screenshots (old nav), live checks after `lh service update`.
