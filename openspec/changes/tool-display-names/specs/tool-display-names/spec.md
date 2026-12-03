## ADDED Requirements

### Requirement: Display name for every tool
Every built-in tool SHALL have a Russian and English display name and description in one catalog. MCP tools SHALL be named «<server> · <tool>» from their exposed name. A test SHALL fail when a tool of the production registry has no catalog entry.

#### Scenario: Every registered tool has a display name
- **WHEN** the daemon runs with the standard tools and every tool it adds (memory, people, settings, reminders, projects, skills, files, office, calendar, inbox, tasks, goals, time)
- **THEN** each tool listed by `GET /v1/permissions` has a catalog entry

#### Scenario: Built-in, MCP and unknown tools
- **WHEN** the names of `reminder_add`, `mcp__github__get_me` and `brand_new` are asked for in Russian
- **THEN** they are «Поставить напоминание», «github · get me» and `brand_new`

### Requirement: Names on approval cards and activity lines
The desktop app SHALL show the display name, never the tool id, in approval card titles, collapsed tool-call lines, the activity summary, the quick ask approval line and the composer tool chip; the Permissions screen SHALL show the name with the id beside it.

#### Scenario: Approval card and collapsed line
- **WHEN** a `project_create` approval and a finished `goal_checkin` call are shown
- **THEN** the card title is «Создать проект» and the line «Отметить прогресс по цели»

### Requirement: Names in Telegram
Telegram approval messages SHALL name the tool by its display name in `ui.language`.

#### Scenario: Telegram approval
- **WHEN** the agent asks to run `note_write` in a Telegram chat
- **THEN** the message starts «Разрешить «Записать заметку»?» and does not contain `note_write`
