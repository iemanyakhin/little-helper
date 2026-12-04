## 1. Data

- [x] 1.1 Migration `0018_plan.sql`: `task_items.planned_start`, `task_items.blocked_by`, `goal_key_results.due_date`, `project_milestones`, `plan_link_proposals` (and `meeting_rules` for add-reflection-sankey)
- [x] 1.2 `lh-proto`: `plan.rs`, new fields of `TaskItem`, `TaskPatch`, `KeyResult`, `KeyResultPatch`; feature `plan`
- [x] 1.3 Settings `nudges.weekly_capacity_h` (1–120, default 30)

## 2. Daemon

- [x] 2.1 `lhd::plan` (pure): bars, lag, weekly load, warnings, critical chain, milestones, links, `would_cycle`; unit tests with a fixed date
- [x] 2.2 `lhd::plans`: plan of a workspace, task project or goal; changes with undo entries; links and proposals; milestones; key result dates
- [x] 2.3 `plan_api.rs` routes; undo ops for milestones and key result dates; undo without a thread journals nothing
- [x] 2.4 Tool `plan_link_propose` (no card, proposal only); display name; `diagram_data` reads the planned start
- [x] 2.5 Integration tests `crates/lhd/tests/it/plan.rs` (plan, drag, edge, loop, proposals, milestones, meetings, errors)

## 3. Desktop

- [x] 3.1 Tauri commands `plan_get`, `plan_task_change`, `plan_link`, `plan_milestone_add|change|delete`, `plan_kr_date` with permissions; test `plan_and_flow_commands`
- [x] 3.2 `src/lib/plan.ts` (types, drag semantics, strings), `src/components/lh/gantt.tsx` (own SVG + `d3-scale`), `src/styles/plan.css`
- [x] 3.3 Tab «План» on the project page and the goal page
- [x] 3.4 Fake bridge: plans with undo; Vitest `gantt.test.tsx`; Playwright `e2e/plan.spec.ts` (both themes + axe, pointer drag)
- [x] 3.5 Showcase screenshot `goal-plan` (light and dark)

## 4. Checks

- [x] 4.1 fmt, clippy, workspace tests, `openspec validate --all --strict`, UI lint/tsc/vitest/playwright
- [ ] 4.2 Live check by the user after `lh service update`: drag a bar on a real project, «Отменить», add a dependency and a milestone
