## Why

The user asked for three things in the chat composer: pick a «проект» for the conversation, call commands and tools with «/», and attach context with «@». Today a message is plain text: the agent does not know which outcome the conversation is about, built-in actions (capture, brief, «что делать сейчас») need another screen or CLI command, and the user cannot point at a task, fact, event, earlier conversation or file without pasting it.

## What Changes

- **Thread project**: a thread may be linked to a task project (outcome from `add-tasks-lists`), `project_id` nullable, set by `PATCH /v1/threads/{id}`. The link is forward-compatible with Ф4 workspace projects (`add-projects`). While the productivity module is on, every model call of the thread gets `Проект: <outcome>` and its open actions (at most 10); `task_add` without a project puts the task in the thread's project, and its approval says so. `GET /v1/threads` shows the project.
- **Thread model**: `PATCH /v1/threads/{id}` also sets `model`; a message without a model uses it before `default_model` (backs `/model`).
- **Command menu** (`/`): `GET /v1/composer/commands` lists built-in commands (`/capture`, `/brief`, `/now`, `/remember`, `/model`, `/project`) and the tools the agent can call now, both filtered by module state. Built-in commands run in the client without the model, through existing endpoints; an unknown `/word` is ordinary text. Choosing a tool sends the message with `tool_hint`; the agent loop tells the model the user asked for that tool. Approval rules are unchanged.
- **Context references** (`@`): `GET /v1/composer/context?q=` searches tasks, task projects, memory facts, today's calendar events, recent threads, files under the allowed roots, and GTD contexts (a filter for `/now`, not a reference). A message carries `context_refs: [{kind, id}]`; the daemon resolves them from its own stores into a bounded «Контекст от пользователя» block with provenance, journals it with the message, and never accepts content from the client. A private fact is refused for a cloud model (403) and its context is hidden from cloud models later in the thread.
- **`/remember`**: `POST /v1/memory/candidates` also accepts `source: {type: thread, thread_id, seq}` from the user (a review candidate, not a fact).
- **CLI**: `lh chat --project <name|id|none>`, `--ref kind:id` (repeatable); `/…` commands in `lh chat` text work like in the app.
- **Desktop UI** (branch `ui/design-system-react`): project chip and picker in the composer, project in the thread list, `/` menu and `@` picker (keyboard-first), context chips.
- Out of scope: Telegram (plain text only), Ф4 workspace projects and project memory scopes.

## Impact

- New capability `composer-context`.
- `lh-proto`: `Thread.project_id|project|model`, `ThreadPatch`, `PostMessage.tool_hint|context_refs`, `user_message.tool_hint|context_refs|context|context_private`, composer types.
- `lhd`: migration `0010_thread_project.sql`, `composer.rs`, threads post/patch/history, `ToolCtx.project_id`, `Tool::prepare_in`, memory proposals from threads.
- `lh-cli`: `lh chat` flags and slash commands. Desktop UI composer.
