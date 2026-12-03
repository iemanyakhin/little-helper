## Context

Threads live in `lh.db` (`threads`, `events`, `turns`). `events` is append-only by triggers. Threads already link to a workspace project (`threads.workspace_id`, change link-task-projects) and to a task project (`project_id`, composer-context). The approved prototype v2 (`docs/design/prototypes-v2/screens.js` `threadList`, `threadMenu`, `project`) defines the UI.

## Decisions

1. **Project = workspace project.** Grouping, the chip, «Переместить» and the filter use `workspace_id`. A task project (outcome) stays on the composer's picker; it does not group the list.
2. **Soft delete.** `deleted_at` hides a thread everywhere (`GET` is 404, posting is 404, lists skip it) until `POST …/restore`. The app's undo is the toast «Удалено · Отменить» (8 s); later, `lh threads --deleted` and `lh thread restore`. A daemon task purges threads deleted more than `threads.keep_deleted_days` (1–365, default 30) ago a minute after start and every 6 hours. The `events_no_delete` trigger now allows deleting events only of a thread whose `deleted_at` is set, so the journal stays append-only for every live thread.
3. **Archive** is `archived_at`; archiving unpins; a new user message clears it (the thread comes back where the user writes). The default list and the project page skip archived threads; `?archived=true` lists them.
4. **Search** scans titles and `user_message`/`assistant_message` texts in Rust (SQLite `LIKE` does not fold Cyrillic case): every query word must appear (lowercase, `ё`→`е`) in the title or a message; the hit carries an 80-character snippet around the first match. The tantivy file index is for documents; an index for chats can come later behind the same API.
5. **Telegram day threads** get `source = telegram` when the bot makes them; migration 0016 backfills today's thread from `telegram_state` and older ones by the localized title «Чат в Телеграме, …» / «Telegram, …». They have no project, so they appear under «Без проекта» with a badge.
6. **List updates.** `Threads` keeps a broadcast channel; create, patch, delete, restore, purge and journal events that change the list (user and assistant messages, approvals, turn end) send `threads_changed {version, thread_id}`. The desktop follows `/v1/threads/changes` like `/v1/people/changes` and re-reads the list; the 30 s poll stays as a fallback.
7. **Desktop routes.** `#/chat/new/<projectId>` opens a new chat in a project (the composer sends the first message with that `workspace_id`); `#/chat/archive` opens the list on the archive. ⌘N and ⌘K «Новый чат» on a project page start in that project; the header's «Новый чат» uses the open thread's project; a group's «+» uses the group's project.
8. **Simple mode** shows the list, search and «Новый чат»; every other action is in «…». Extended adds the project filter and model addresses.

## Risks

- A full scan per search is O(messages); fine for a personal history (thousands of messages). If it gets slow, add an FTS table behind `?q=`.
- An old service ignores the new query parameters and returns everything; the app sees the missing `thread_organization` feature and offers «Обновить службу».
