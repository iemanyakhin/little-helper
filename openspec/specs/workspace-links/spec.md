# workspace-links Specification

## Purpose
Links between work items and projects: tasks and outcomes linked to a project, threads linked to a project, and the project block in the prompt.

## Requirements

### Requirement: Link outcomes to a project
`PUT /v1/workspaces/{id}/outcomes/{project_id}` SHALL link a task project (outcome) to a workspace project, replacing an earlier link of that outcome; `DELETE` SHALL unlink it. Unknown ids SHALL be `not_found`. Removing either side SHALL drop the link. `GET /v1/workspaces/{id}` SHALL list the linked outcomes with their open actions, the goals linked to those outcomes and the threads linked to the project or its outcomes.

#### Scenario: Project show lists linked outcomes, actions and goals
- **WHEN** outcome «Сводка Q4» with open action «Собрать PDF» is linked to project P, a goal is linked to the outcome, a thread is linked to the outcome, and P is shown
- **THEN** the detail lists the outcome with «Собрать PDF», the goal and the thread; after unlinking, none of them

### Requirement: Thread linked to a project
`PATCH /v1/threads/{id} {workspace_id}` SHALL link a thread to a workspace project (`null` clears; unknown id `invalid_request`); `GET /v1/threads` SHALL return `workspace_id` and the project name as `workspace`. The effective project of a thread SHALL be its own `workspace_id`, else the project its outcome is linked to. The composer context search SHALL list workspace projects first (group «Проекты», each with its outcomes as subtitle), then outcomes (group «Результаты»).

#### Scenario: Thread picks a workspace project
- **WHEN** a thread is patched with a workspace project id, then with `null`, then with an unknown id
- **THEN** the thread list shows the project's id and name, then neither, then the request is `invalid_request`

### Requirement: Project block in the prompt
Every model call of a thread with an effective project SHALL carry `Проект: <name> (папка: <path>; память проекта: project:<id>)` and at most 1500 bytes of the start of the project's `AGENTS.md`; when the thread also has an outcome, its outcome line and open actions SHALL follow. Memory retrieval SHALL use that project's scope.

#### Scenario: Prompt line includes the workspace project
- **WHEN** a thread is linked to outcome «Сводка Q4», which is linked to project «Отчёт» whose AGENTS.md says «Цифры со ссылками на страницы», and a message is posted
- **THEN** the system prompt contains `Проект: Отчёт`, the folder, `project:<id>`, «Цифры со ссылками на страницы», and «Сводка Q4»
