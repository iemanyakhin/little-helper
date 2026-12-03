## 1. Daemon

- [x] 1.1 Migration 0016: `threads.pinned`, `archived_at`, `deleted_at`, `source` (Telegram backfill); `events_no_delete` allows deleting events only of a deleted thread
- [x] 1.2 Store: `query_threads` (project, archived, deleted, search with snippet, pinned first), `set_thread_title|pinned|archived`, `delete_thread`, `restore_thread`, `purge_deleted`; a user message clears `archived_at`; `last_model`; Telegram day threads marked `source = telegram`; project detail skips archived and deleted threads
- [x] 1.3 `Threads`: `query`, `delete` (stops a running turn), `restore`, `purge_deleted` (1 min after start, then every 6 h), `get` is 404 for deleted threads, `threads_changed` broadcast; setting `threads.keep_deleted_days` (1–365, default 30)
- [x] 1.4 API: `GET /v1/threads?project&archived&deleted&q`, `PATCH` `title|pinned|archived`, `DELETE /v1/threads/{id}`, `POST /v1/threads/{id}/restore`, SSE `GET /v1/threads/changes`; feature `thread_organization`; lh-proto types; lh-client `query_threads`, `delete_thread`, `restore_thread`, `organize_thread`
- [x] 1.5 Tests `crates/lhd/tests/thread_organization.rs`: `rename_pin_and_archive` («Rename, pin and archive», «Default list»), `writing_in_an_archived_thread_brings_it_back`, `move_between_projects_and_filter`, `search_in_titles_and_messages`, `delete_and_undo`, `list_updates_are_announced`, `health_lists_the_feature`; store unit tests `purge_after_the_keep_period`, `telegram_day_threads_are_marked`, `search_folds_case_and_yo`, `snippet_cuts_around_the_match`; lh-client `list_path_encodes_filters`

## 2. CLI

- [x] 2.1 `lh threads [--project] [--archived|--deleted] [--search] [--json]`, `lh thread rename|move|pin|unpin|archive|unarchive|delete|restore`
- [x] 2.2 Tests: `crates/lh-cli/tests/chat.rs` `organizing_threads`; unit `line_marks_pinned_and_telegram_threads`

## 3. Desktop

- [x] 3.1 Tauri commands `threads_query`, `thread_update`, `thread_delete`, `thread_restore` (capabilities); watcher `/v1/threads/changes` → `threads-changed`; Rust tests `empty_workspace_moves_out_of_the_project`, event parsing
- [x] 3.2 Chat list beside the chat (groups, pinned, Telegram badge, search, archive, Extended filter), «…» menu (Radix DropdownMenu), undo toasts, header with project chip, «Новый чат» in the same project, routes `#/chat/new/<id>` and `#/chat/archive`, ⌘N/⌘K from a project page, ⌘K «Архив разговоров»
- [x] 3.3 Project page tabs «Разговоры» (title, last message, model, «…») and «О проекте»; post-create commands above the tabs
- [x] 3.4 Vitest `src/pages/chat-organization.test.tsx` (every desktop scenario by name, helpers); updated `chat-page.test.tsx`, `projects-page.test.tsx`; fake bridge filters, search and organization commands
- [x] 3.5 Playwright `e2e/chat-organization.spec.ts` in both themes with axe («Chat organization works and is accessible»); `screens.spec.ts`, `projects.spec.ts` follow the new layout

## 4. Checks

- [x] 4.1 `cargo fmt`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace`, `openspec validate --all --strict`, UI lint/tsc/vitest/build; Playwright runs in CI (the 8 GB Air has too little disk for WebKit)
- [ ] 4.2 Live check by the user after `lh service update`: organize threads in the app and with `lh threads`, delete one and undo it from the toast
