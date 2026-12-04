## Why

Visualization plan V3.5: «На что на самом деле ушла неделя/месяц/квартал — и совпадает ли это с моими целями?» The weekly review and goal reflections list items but do not show where time and activity went, and meetings from the calendar are not tied to projects.

## What Changes

- Daemon `GET /v1/flows`: flows of a period (week, month, quarter, 12-week cycle, custom) `period → area → project → activity kind` (done tasks, meetings by duration, conversations with the assistant, goal check-ins, contacts with people) or `period → project → goal`, in hours or counts, optionally with the period before. Feature `flows`.
- Meetings are bound to projects by rules: an explicit `#tag`, the same title, an attendee, a keyword, else the project's name in the title; the rest are «Без проекта» with suggestions. «Привязать» stores a rule (`POST /v1/flows/rules`), so the same meetings are bound from then on.
- `POST /v1/flows/observations`: the brief model phrases observations and a question from the computed facts only; a failure or a number that is not in the facts gives the plain text.
- People are only counted in flows; no names leave the daemon in flows or in the observation facts.
- Desktop: «Куда ушло время» in «Итоги недели» and «Куда шло время» in a goal's reflection (the goal view with the goal's flow highlighted), with `d3-sankey` (BSD-3) drawn as SVG in the design system, a table view, comparison, «Привязать», «Наблюдения».

## Capabilities

### New Capabilities
- `reflection-flows`: flows of a period, meeting rules, observations, and their desktop panels.

## Impact

- `crates/lh-proto`: flow types in `plan.rs`, feature `flows`.
- `crates/lhd`: `flows.rs` (pure), flows in `plans.rs`, routes in `plan_api.rs`, `store/plan.rs` (rules, chat activity, check-ins), `People::interaction_dates`.
- `apps/desktop`: Tauri commands `flows_get`, `flows_observe`, `flow_rules`, `flow_rule_add`, `flow_rule_delete`; `src/components/lh/sankey.tsx`; review and goal pages; `d3-sankey`.
