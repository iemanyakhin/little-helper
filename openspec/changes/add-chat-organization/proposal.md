## Why

UX research (`docs/design/ux-research-2026-12.md`, H17, P1-9) found the conversation list hidden behind a «Разговоры» menu with no way to rename, file, pin, archive or delete a chat, and no search over chats. The approved prototypes v2 (`docs/design/prototypes-v2`: `chat.html`, `project.html`; PR #7) put conversations into projects: a visible list grouped by project, «Новый чат» everywhere, a «…» menu, a project chip in the chat header and a «Разговоры» tab on the project page. Threads already carry a workspace project (`workspace_id`, change link-task-projects); this change adds the rest.

## What Changes

- **Daemon** (migration 0016): thread `pinned`, `archived_at`, soft `deleted_at`, `source` (`telegram` for the bot's day threads, backfilled), `last_model` (latest turn). `PATCH /v1/threads/{id}` also takes `title`, `pinned`, `archived` (move stays `workspace_id`). `DELETE /v1/threads/{id}` soft-deletes and returns `purge_at`; `POST /v1/threads/{id}/restore` undoes it; deleted threads are purged after `threads.keep_deleted_days` (default 30) with their journal — the only way events ever leave the journal. `GET /v1/threads` filters by `project` (id or `none`), `archived`, `deleted` and `q` (every word in the title or a user/assistant message, case- and ё-insensitive, with a snippet); pinned first. Writing in an archived thread brings it back. SSE `GET /v1/threads/changes` (`threads_changed`). Feature `thread_organization` in `/v1/health`.
- **CLI**: `lh threads [--project <name|id|none>] [--archived|--deleted] [--search <words>] [--json]`; `lh thread rename|move|pin|unpin|archive|unarchive|delete|restore`.
- **Desktop**: a thread list beside the chat (prototype v2): «Новый чат» (⌘N), search over titles and text, «Закреплённые», one group per project and «Без проекта» last, a Telegram badge on the bot's day threads, «Архив (n)», a project filter in Extended mode; the «…» menu (rename, move, pin, archive, delete with the toast «Удалено · Отменить»); the chat header with the project chip and «Новый чат» in the same project; the project page gets tabs «Разговоры» (title, last message time, model, «…») and «О проекте»; a chat started from a project (its page, its group «+», ⌘N/⌘K on its page) inherits it; ⌘K «Архив разговоров». The app follows `threads_changed`.

Out of scope: a trash screen in the app (CLI `--deleted`/`restore` cover it), bulk actions, drag and drop, full-text index for chats (the file index stays for documents; search is a scan for now).

## Capabilities

### New Capabilities
- `thread-organization`: pin, archive, rename, move, soft delete with restore and purge, filtered listing and search, list updates.
- `desktop-chat-organization`: the chat list, «…» menu, header chip, project page «Разговоры», new chats in a project.

### Modified Capabilities
- `threads`: the default list leaves archived and deleted threads out; purge of deleted threads is the one exception to the append-only journal.
- `cli-chat`: `lh threads` filters and `lh thread` organization commands.

## Impact

`crates/lhd` (migration, store, threads, api, settings), `crates/lh-proto` (`Thread` fields, `ThreadQuery`, `ThreadPatch`, `ThreadDeleted`, `ThreadsChanged`, feature), `crates/lh-client`, `crates/lh-cli`, `apps/desktop/src-tauri` (4 commands, watcher), `apps/desktop/ui` (chat page, project page, palette, routes). Older services ignore the new list parameters; the app reports them as outdated through the feature list.
