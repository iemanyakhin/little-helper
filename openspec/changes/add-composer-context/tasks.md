# Tasks

## 1. Wire types and storage

- [x] 1.1 `lh-proto` composer types (`ContextRef`, `ThreadPatch`, `COMMANDS`, `SlashCommand`, picker types); `Thread.project_id|project|model`; `PostMessage.tool_hint|context_refs`; `user_message` fields
- [x] 1.2 Migration `0010_thread_project.sql` (threads.project_id, threads.model)

## 2. Daemon

- [x] 2.1 `PATCH /v1/threads/{id}` (project, model); thread model in message model resolution
- [x] 2.2 Project block in the system prompt; `ToolCtx.project_id`; `task_add` default project and approval text (`Tool::prepare_in`)
- [x] 2.3 `GET /v1/composer/commands`, `GET /v1/composer/context`
- [x] 2.4 Context resolution (bounded, labelled, privacy), tool hint check, history text
- [x] 2.5 Thread-source memory proposals

## 3. CLI

- [x] 3.1 `lh chat --project`, `--ref`, slash commands

## 4. Tests

- [x] 4.1 HTTP (`crates/lhd/tests/composer.rs`): one test per scenario
- [x] 4.2 CLI (`crates/lh-cli/tests/chat.rs`): `cli_refs_and_project`, `cli_slash_capture`

## 5. Desktop UI (branch ui/design-system-react)

- [x] 5.1 Project chip/picker in the composer, project in the thread list
- [x] 5.2 `/` menu (cmdk, keyboard), `@` picker with groups and chips; messages carry `tool_hint`/`context_refs`
- [x] 5.3 vitest (`composer.test.ts`, chat-page «composer context»), Playwright `e2e/composer.spec.ts` both themes + axe, compare pair `chat-composer`; app commands test `composer_commands_reach_the_daemon`

## 6. Live check

- [ ] 6.1 `lh chat --ref fact:<non-private id>` on chatgpt/gpt-6-luna (one call). 2026-12-02 11:10 MSK, service restarted on 20cf450: the post and server-side resolution worked on the real data (thread 01a235cf-98f4-711f-8993-bfa18cca1bf1: `user_message.context` holds the labelled block «Факт из памяти (preference): Не пьёт кофе, пьёт чай»), but the turn failed `auth`: lhd's read of the ChatGPT token timed out (30 s) waiting for a macOS Keychain approval. Not retried. Pending: the user answers the Keychain dialog («Always Allow»), then repeat the call.

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 6.1 a model turn with `lh chat --ref fact:<id>` (failed on the Keychain wait); `/` and `@` menus and the project chip in the app.
