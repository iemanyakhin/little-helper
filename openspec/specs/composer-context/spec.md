# composer-context Specification

## Purpose
The chat composer's context: a thread's project and model, slash commands, tool hints and `@` references to facts, files and items that the daemon resolves into a bounded context block, with privacy rules for cloud models.

## Requirements

### Requirement: Thread project
A thread SHALL have an optional `project_id` naming a task project, set or cleared by `PATCH /v1/threads/{id}` (`null` clears, an absent field is unchanged). An unknown project SHALL be `invalid_request`; linking while the productivity module is off SHALL be `invalid_request`. `GET /v1/threads` and `GET /v1/threads/{id}` SHALL return `project_id` and the project's outcome as `project`. Deleting the project SHALL unlink it.

#### Scenario: Patch thread project
- **WHEN** a thread is patched with the id of an active project, then with `null`
- **THEN** the thread first shows that `project_id` and outcome in the thread list, then neither

#### Scenario: Unknown project refused
- **WHEN** a thread is patched with a project id that does not exist
- **THEN** the response is 400 `invalid_request` and the thread is unchanged

### Requirement: Project in the prompt
While the productivity module is on, every model call of a thread linked to a project SHALL carry in the system prompt the line `Проект: <outcome>` and at most 10 of its open actions. `task_add` without a project SHALL create the task in the thread's project, and its approval SHALL name that project.

#### Scenario: Project line in the prompt
- **WHEN** a message is posted in a thread linked to «Запустить сайт» with open action «Купить домен»
- **THEN** the system prompt of the model call contains `Проект: Запустить сайт` and «Купить домен»

#### Scenario: Task defaults to the thread project
- **WHEN** the model calls `task_add {title}` in that thread and the user allows it
- **THEN** the approval details name the project and the created task belongs to it

### Requirement: Thread model
`PATCH /v1/threads/{id}` SHALL set or clear `model`; a message without a model SHALL use the thread's model before `default_model`. A model whose provider is not configured SHALL be `invalid_request`.

#### Scenario: Thread model used
- **WHEN** a thread's model is set to `fake/other` and a message is posted without a model
- **THEN** the turn runs on `fake/other`

### Requirement: Command menu
`GET /v1/composer/commands` SHALL list the built-in commands (`capture`, `brief`, `now`, `remember`, `model`, `project`) and the tools the agent can call now, leaving out commands and tools of modules that are off. A built-in command SHALL run in the client without the model; text starting with `/` that is not a built-in command SHALL be sent as ordinary text.

#### Scenario: Module-gated commands hidden
- **WHEN** the productivity module is off
- **THEN** the list has `capture`, `remember`, `model` but not `brief`, `now`, `project`, and no task tools

### Requirement: Tool hint
A message MAY carry `tool_hint` naming a tool offered now; otherwise the post SHALL be `invalid_request`. The model SHALL receive the user text followed by a note that the user asked to use that tool. Approval rules SHALL be unchanged.

#### Scenario: Tool hint reaches the prompt and approvals still apply
- **WHEN** a message with `tool_hint: note_write` is posted and the model calls `note_write`
- **THEN** the user message sent to the model mentions `note_write`, and the call waits for approval

### Requirement: Context references
A message MAY carry up to 10 `context_refs` `{kind, id}` with kind `task`, `project`, `fact`, `event`, `thread` or `file`. The daemon SHALL resolve them from its own stores when the message is posted, never from client-supplied content, and SHALL journal the resolved block in the `user_message` with the refs. An unknown, missing or module-off reference SHALL fail the post with `invalid_request`.

#### Scenario: Missing ref refused
- **WHEN** a message references `task:nope`
- **THEN** the post is 400 `invalid_request` and nothing is journaled

### Requirement: Bounded context block
The resolved block SHALL be headed «Контекст от пользователя»; each item SHALL be a data block labelled `context:<kind>:<id>`, cut to 4 KiB (files 8 KiB), and the block cut to 24 KiB. Files SHALL obey the file-tool roots and secret deny-list.

#### Scenario: Refs resolved and bounded
- **WHEN** a message references a task, a fact and a large text file under an allowed root
- **THEN** the model receives the text, then «Контекст от пользователя» with three labelled data blocks, the file cut with a note, and the journal holds the same block

#### Scenario: Secret file refused
- **WHEN** a message references a file named `.env` under an allowed root
- **THEN** the post is 400 `invalid_request`

### Requirement: Private facts only for local models
A reference to a private fact SHALL be refused with 403 `forbidden` when the message's model is not local. Context with a private fact posted for a local model SHALL be replaced by a note when a later model call of the thread is not local. The picker SHALL list private facts as disabled with a reason unless the target model is local.

#### Scenario: Private fact refused for a cloud model
- **WHEN** a message for `fake/m` references a private fact
- **THEN** the post is 403 `forbidden`, and the picker for `fake/m` lists the fact as disabled

#### Scenario: Private fact attached for a local model
- **WHEN** the same message is posted for `local/m`
- **THEN** the model receives the fact's text

### Requirement: Context picker search
`GET /v1/composer/context?q=&model=&thread=` SHALL return groups of at most 8 matches: tasks (open), projects (active), contexts (GTD contexts as `gtd_context`, a filter, not a reference), facts, today's calendar events, recent threads (not `thread`), and files by name under the allowed roots (only for a query of 2+ characters). Task, project, context and event groups SHALL appear only while the productivity module is on.

#### Scenario: Picker groups
- **WHEN** the picker is searched for «теле» with a task «Позвонить в телефонную компанию» `@телефон`
- **THEN** the tasks group has the task and the contexts group has `@телефон` as `gtd_context`

### Requirement: Proposals from a thread
`POST /v1/memory/candidates` SHALL accept `source: {type: thread, thread_id, seq}` for an existing thread and queue a review candidate, without the MCP setting or log.

#### Scenario: Remember from the composer
- **WHEN** `/remember Я пью кофе без сахара` is sent from a thread
- **THEN** a candidate with that text and the thread as source is in the review queue and no fact is stored

### Requirement: CLI composer
`lh chat` SHALL accept `--project <name|id|none>` (links the thread before posting), repeatable `--ref kind:id`, and text that is a built-in command, run as in the app: `/capture`, `/brief`, `/now`, `/remember`, `/model`, `/project`.

#### Scenario: CLI refs and project
- **WHEN** `lh chat --project "Запустить сайт" --ref fact:<id> "что дальше?"` is run
- **THEN** the thread is linked to the project and the message carries the reference

#### Scenario: CLI slash capture
- **WHEN** `lh chat "/capture купить молоко"` is run
- **THEN** «купить молоко» is in the Inbox and no model is called

### Requirement: People references
The `@` picker SHALL have a group «Люди» (private persons disabled for cloud models with a reason); a `person` reference SHALL send the person card computed by code, and a reference to a private person SHALL be refused for a cloud model.

#### Scenario: @ persons in the composer
- **WHEN** «Олег» (non-private) and «Ольга» (private) exist and the user searches «ол» with a cloud model
- **THEN** both are listed with «Ольга» locked, a reference to «Ольга» answers 403, and a reference to «Олег» reaches the model as «Человек: Олег … контактов не было»
