## Why

Ф4 plan row: «связь проект-результата с проектом Little Helper». A GTD project (an outcome with next actions, `add-tasks-lists`) is often *about* a folder project: «Выпустить 1.0» belongs to the `little-helper` repository, «Сводка Q4» to the documents project. Today a thread can be linked to an outcome only, so the model knows the outcome and its actions but not the folder, its `AGENTS.md` or its memory scope; and a project page cannot show the outcomes, actions and goals that are about it.

## What Changes

- **Link** an outcome to a workspace project: `PUT /v1/workspaces/{id}/outcomes/{project_id}` / `DELETE …` (table `workspace_outcomes`, one workspace per outcome, both sides cascade). `GET /v1/workspaces/{id}` lists linked outcomes with open actions, goals linked to those outcomes and threads linked to the project or its outcomes. CLI `lh project link|unlink <project> <outcome-id>`; `lh project show` prints them.
- **Thread project picker**: `PATCH /v1/threads/{id} {workspace_id}` links a thread to a workspace project directly; `GET /v1/threads` returns `workspace_id` and `workspace` (name). The composer's picker lists workspace projects first, each with its outcomes, then outcomes not linked to any project.
- **Prompt**: in a thread whose effective project (its own, else its outcome's) is set, every model call carries `Проект: <name> (папка: <path>; память проекта: project:<id>)`, the bounded start of its `AGENTS.md` (≤ 1500 bytes), and — when the thread has an outcome — the existing outcome line and open actions under «Результат». Memory retrieval and `memory_remember {scope: project}` use that project's scope (see add-projects, project-memory).

## Capabilities

### New Capabilities
- `workspace-links`: outcome ↔ project links, thread project, the prompt block, project detail lists.

### Modified Capabilities
None (the existing «Project in the prompt» requirement of `composer-context` still holds for threads linked to an outcome only).

## Impact

Migration `0014_workspaces.sql` (shared with add-projects), `crates/lhd/src/{composer,threads,workspaces}.rs`, `lh-proto` (`Thread.workspace_id`, `ThreadPatch.workspace_id`), CLI, desktop composer picker.
