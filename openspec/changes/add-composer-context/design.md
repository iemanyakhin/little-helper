## Context

The composer sends `{text, model}` to `POST /v1/threads/{id}/messages`. Task projects (outcomes) exist in `lh.db` since `add-tasks-lists`; workspace projects with memory scopes are Ф4 (`add-projects`) and not built. Tools are registered per module and filtered by module state at every model call.

## Decisions

### Project = task project for now
`threads.project_id` references `task_projects(id)` (`ON DELETE SET NULL`). It is the only kind of project that exists. When Ф4 adds workspace projects, `link-task-projects` already plans to link an outcome to a workspace project; the thread column can then hold a workspace project id with a kind column added in that change. We do not invent a project table now.

Effect, only while the productivity module is on (project data belongs to it):
- System prompt: `Проект: <outcome> (…)` then `Открытые действия (N):` with at most 10 open (`next`/`waiting`) actions, read before every model call (cheap: one indexed query).
- `task_add` with neither `project` nor a project id gets the thread's project (`ToolCtx.project_id`). The approval text shows `project: <outcome> (the thread's project)`; `Tool::prepare_in(args, ctx)` was added for that (default: `prepare(args)`).

### Thread model
`threads.model` (nullable). Message model resolution: request `model` → thread `model` → `default_model`. `PATCH` checks that the provider is configured. This makes `/model` work the same in the app and `lh chat -t`.

### Commands run in the client
Built-in commands map to existing endpoints, so no command executor is added to the daemon: `/capture` → `POST /v1/inbox`; `/brief` → `GET /v1/briefs/today` shown as a local (not journaled) message; `/now [@ctx]` → `GET /v1/now`; `/remember` → `POST /v1/memory/candidates` with a thread source; `/model` and `/project` → `PATCH /v1/threads/{id}`. The catalog lives in `lh-proto` (`COMMANDS`, `SlashCommand::parse`) so the CLI and the daemon list agree; the UI gets it from `GET /v1/composer/commands`. A `/word` that is not a built-in command is ordinary text (paths like `/tmp` stay text).

### Tool hint, not tool call
Choosing a tool in the menu sends `tool_hint: <name>`. The daemon checks the tool is offered now (module on) and journals the hint in `user_message`; history appends `[The user asked to use the tool `X` for this message. Approval rules still apply.]` to the user text. The model still decides the arguments; `write`/`external` calls still ask. No bypass exists to test against other than this.

### References resolved by the daemon
`context_refs: [{kind, id}]`, kinds `task`, `project`, `fact`, `event`, `thread`, `file`, at most 10 (duplicates dropped). Resolution happens once, when the message is posted, and the result is journaled in `user_message.context` so history is stable and the user can see exactly what was sent. Sources: task/project rows (open actions), memory facts (current only), today's calendar events (id `calendar_id:uid:instance`), the last 6 messages of a thread (400 chars each), the first 8 KiB of a text file resolved through the file-tool path policy (roots, secret deny-list). Each item is wrapped in `<<<DATA source=context:kind:id>>>`, cut to 4 KiB (files 8 KiB); the block is cut to 24 KiB, items that do not fit are counted in a note. Any unknown, missing or out-of-module reference fails the post with `invalid_request` (nothing is journaled).

Privacy: a private fact with a non-local model fails with 403 `forbidden`. With a local model it is attached and the message is marked `context_private`; if a later turn of the thread runs on a cloud model, that context is replaced by a note in the history. The picker lists private facts as `disabled` with a reason unless the target model is local.

### Picker search
`GET /v1/composer/context?q&model&thread` returns groups (tasks, projects, contexts, facts, events, threads, files), at most 8 items each; productivity groups only when the module is on; files only for `q` of 2+ characters, by file name, at most 5000 entries walked, hidden and secret files skipped. GTD contexts (`@телефон`) come in a «Контексты» group with kind `gtd_context`: the UI uses them as a filter chip for `/now`; they are not references.

### `/remember` proposals
`POST /v1/memory/candidates` accepts `source: {type: "thread", thread_id, seq}` when the thread exists: a candidate for the review queue (the user still accepts it and chooses private). MCP rules (`allow_propose`, access log) apply only to `mcp` sources.

## Risks

- A file reference sends file content to a cloud model: the user picked it explicitly; secret files are refused by the path policy.
- Context is a snapshot: a task edited after the message is not refreshed (by design, provenance).
- Telegram does not get these features (out of scope).
