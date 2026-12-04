## ADDED Requirements

### Requirement: Project names resolve to workspace projects first
`/project <name>` (app and `lh chat`) and `lh chat --project` SHALL resolve a workspace project (folder) first, as the app's project picker does: by id, equal name or the only name containing it. A task project (outcome) SHALL match only when no folder does. Several matches SHALL be refused with their names; `-`/`none` SHALL unlink both.

#### Scenario: /project prefers workspace projects
- **WHEN** the app resolves `/project` names against folders and outcomes
- **THEN** a folder wins over an outcome of the same name, an outcome is found when no folder matches, several folders give `many` with their names, and `-` unlinks

### Requirement: Threads of an outcome from the CLI
`lh threads --project` SHALL accept a workspace project or, when none matches, a task project, and list the threads linked to it.

#### Scenario: CLI project prefers the workspace project
- **WHEN** a workspace project and an outcome are both named «Отчёт Q4 (демо)», `lh chat "/project Отчёт Q4 (демо)"` runs, then `/project рассыл` for the outcome «Запустить рассылку», `/project йт` with folders «Сайт» and «Сайт для мамы», and `/project -`
- **THEN** the first thread is in the folder and has no outcome and `lh threads --project "Отчёт Q4 (демо)"` lists it; the second is linked to the outcome and `lh threads --project "Запустить рассылку"` lists only it; the third fails listing «Сайт», «Сайт для мамы»; the last prints `project: none`
