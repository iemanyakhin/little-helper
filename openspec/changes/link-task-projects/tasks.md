## 1. Links

- [x] 1.1 `workspace_outcomes` (migration 14), `PUT|DELETE /v1/workspaces/{id}/outcomes/{project_id}`, detail lists (outcomes + open actions, goals, threads); test `project_show_lists_linked_outcomes_actions_and_goals`
- [x] 1.2 `PATCH /v1/threads/{id} {workspace_id}`, `Thread.workspace_id/workspace`, effective project; test `thread_picks_a_workspace_project`

## 2. Prompt and composer

- [x] 2.1 Project block in the system prompt (name, folder, scope, AGENTS.md ≤ 1500 bytes, outcome lines); test `prompt_line_includes_the_workspace_project`
- [x] 2.2 Composer context search: «Проекты» group first, outcomes as «Результаты»
- [x] 2.3 CLI `lh project link|unlink`, `lh project show` lists outcomes, actions, goals
- [ ] 2.4 Desktop thread picker: workspace projects first with their outcomes, then unlinked outcomes
