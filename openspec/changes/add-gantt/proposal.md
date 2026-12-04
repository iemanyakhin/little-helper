## Why

Visualization plan V1 (`docs/plans/visualization.md`): projects and goals need a plan that shows what happens when, what is late and where a week is overloaded, and that can be changed by dragging. The chat diagrams (V0, `add-chat-diagrams`) only show a picture; dates there cannot be moved and tasks know no dependencies or planned starts.

## What Changes

- Task items get a **planned start** (`planned_start`, `YYYY-MM-DD`) and **confirmed dependencies** (`blocked_by`, item ids); task projects get **milestones**; key results get an own **target date** (`due_date`). Migration `0018_plan.sql`.
- Settings: `nudges.weekly_capacity_h` (default 30, «Цели и напоминания») — the weekly capacity the plan checks.
- Daemon: `GET /v1/plan?workspace=|project=|goal=` computes bars (start = planned start, else «отложить до», else today; length = estimate, else until the due date), lag, weekly load of all open items against the capacity, milestones (project milestones, key results, goal targets, calendar meetings bound to the plan), dependency arrows, warnings for blocked items and the critical chain (only when the plan has dependencies). Feature `plan`.
- Changes: `PATCH /v1/plan/tasks/{id}` (a drag of the bar sends start and due, a drag of the edge only due), links (`POST /v1/plan/links`, `/remove`, proposals `/confirm`, `/reject`), milestones, key result dates. Every change answers with a one-line summary and an undo id (`POST /v1/undo/{id}`, 60 minutes). A loop of dependencies is refused (409 `dependency_cycle`).
- Model-inferred dependencies: tool `plan_link_propose` (runs without a card, changes nothing) stores a proposal; the plan shows it dashed until the user confirms it.
- Desktop: tab «План» on the project page and the goal page — own SVG with `d3-scale`, zoom week/month/quarter, today line, overloaded weeks, arrows, drag with «Сделано · Отменить», keyboard (← →, Shift + ← →), a table view with date fields, dependencies and milestones; the critical chain toggle in Extended mode; both themes.

## Capabilities

### New Capabilities
- `plan-gantt`: the plan of a project or goal (data, changes, undo, dependencies, milestones, capacity) and its desktop tab.

## Impact

- `crates/lh-proto`: `plan.rs`, `TaskItem.planned_start|blocked_by`, `TaskPatch.planned_start`, `KeyResult.due_date`, `KeyResultPatch.due_date`, feature `plan`.
- `crates/lhd`: migration 0018, `store/plan.rs`, `plan.rs` (pure), `plans.rs` (service), `plan_api.rs`, `tools/plan.rs`, undo ops `MilestoneRestore|MilestoneRecreate|KeyResultDateRestore`, screen undo entries without a thread, `settings.nudges.weekly_capacity_h`, `diagram_data` respects the planned start.
- `crates/lh-core`: display name of `plan_link_propose`.
- `apps/desktop`: Tauri commands `plan_*`, `src/components/lh/gantt.tsx`, `src/lib/plan.ts`, `src/styles/plan.css`, `d3-scale` (ISC).
