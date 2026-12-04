## Context

The V0 tool `diagram_data` already computes bars of a project or goal for Mermaid (`crates/lhd/src/diagrams.rs`). The plan needs more: planned starts, dependencies, milestones of projects, own dates of key results, a weekly capacity, edits by drag with undo, and meetings from the calendar. Tasks belong to task projects (outcomes); the project page is a workspace project that links outcomes.

## Decisions

1. **Library: own SVG + `d3-scale`.** `frappe-gantt` (MIT) builds its own DOM and CSS, has no milestones of several kinds, no keyboard handling and no accessible names, and its colors are not token based; wrapping it would mean overriding most of it. Our chart is small: rows, rects, a time scale (`scaleUtc`), arrows. Own SVG keeps the design tokens (both themes), roles and names per bar, keyboard moves and a table view. `d3-scale` (ISC) is already in the tree through Mermaid.
2. **Code computes, the screen draws.** `lhd::plan` is pure (inputs: projects with items and milestones, goals with key results, meetings, all items, proposals, today, zone, capacity, week start) and tested with a fixed date. The screen only turns a pointer offset into whole days (`dragChange`) and sends dates; the daemon checks them (`YYYY-MM-DD` only, due not before start, open items only).
3. **Bars.** Open item: start = `planned_start` → `defer_until` → today; end = start + estimate in 8-hour days, else the due date, else one day. Past due: the bar runs to today, `overdue`, lag = days since due. Otherwise lag = days the end is after the due date. Done items keep V0's rule. `diagram_data` reads the planned start too.
4. **Drag semantics (decision of 2026-12-04).** Dragging the bar moves the start and the due date together (an item without a due date gets only a start); dragging the right edge changes only the due date. Keyboard: ← → move by a day, Shift + ← → change the due date.
5. **Undo.** A plan change stores the inverse in `undo_log` with an empty thread id (`TaskRestore`, `MilestoneRestore`, `MilestoneRecreate`, `KeyResultDateRestore`); `POST /v1/undo/{id}` runs it and journals nothing when there is no thread. Conflicts (changed again since) answer 409 `undo_conflict` as for chat actions.
6. **Dependencies.** Confirmed ids live in `task_items.blocked_by` (JSON), so the item snapshot of an undo covers them. Adding a link checks reachability (`would_cycle`) and refuses a loop with 409 `dependency_cycle`. Warnings: `blocked` (an open item it waits for), `starts_before_blocker` (starts on or before that item's end), `late`.
7. **Model-inferred links (decision of 2026-12-04).** The model may only propose (`plan_link_propose`, table `plan_link_proposals`); the plan draws proposals dashed, they make no warnings or chain, and become dependencies when the user confirms them. The tool runs without a card because it changes nothing the user relies on.
8. **Critical chain (decision of 2026-12-04).** The longest chain by days through confirmed links among the plan's bars; empty without links. The toggle shows only in Extended mode.
9. **Capacity and load.** `nudges.weekly_capacity_h` (1–120, default 30). Each open item's estimate is spread evenly over the days of its bar from today on and summed per week (the user's week start); all projects count, the plan's own share is reported apart. Busy meetings are summed per week and shown, not counted against the capacity (a work calendar would make every week «over»).
10. **Meetings as milestones.** Calendar events (cache, 28 days back, 120 ahead) are bound to projects by the flow rules of `add-reflection-sankey` (tag, title, attendee, keyword, the project name in the title); events bound to the plan's projects are milestones with their time.
11. **Key result dates.** A key result shows on its done date, else its own `due_date`, else the goal target; dragging it sets `due_date`.

## Risks

- A drag computes days from pixels in the webview: rounding is to whole days and the daemon validates the result.
- Spreading estimates evenly is a simplification; it is stated under «Нагрузка по неделям».
