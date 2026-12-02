## Why

The user cannot find a Goals screen with progress: goals (concept §5.15, part `goals` of the "Productivity and goals" module, phase Ф5 in the plan) are declared in the module registry but not built. Scenario 11 of the concept ("Хочу к лету пробежать полумарафон") needs the whole loop at MVP depth: a goal with a framework, analysis by the model into a plan the user accepts, a next action in the task lists, progress computed by code from check-ins, and a short reflection on a schedule.

## What Changes

- **Storage** (migration `0011_goals.sql`, kept when the module or part is off): `goals` (title, level `life|year|quarter|project`, area `personal|work`, framework, why, status `active|paused|done|dropped`, start and target dates computed by code, linked task project ids, next action task id, if-then plans, reflection RRULE override), `goal_key_results` (metric with start/target/current and unit, or milestone with done), `goal_checkins` (value or milestone done, date, note), `goal_analyses` (stored model proposals with their status), `goal_reflections` (date, kind, questions and answers, model summary).
- **Progress by code only**: KR fraction linear from start to target (clamped), goal percent = mean of KRs, else the share of done actions of linked projects; expected percent from time elapsed between start and target date; status `on_track | behind | no_target`; trend of the last 5 check-ins (`up | flat | down`); `stalled` when an active goal had no check-in, no done linked action and no change for `nudges.stalled_after_days`; `needs_next_action` when an active goal has no open next action.
- **Frameworks** «Планирование проекта» (default), SMART, OKR, WOOP®, «12-недельный год»: neutral ids, intake/reflection questions and default review cadence (RRULE) in code; the method text for the model comes from the `goal-frameworks-coach` skill (same authors and license, vendored with its notices).
- **Analysis** (`POST /v1/goals/{id}/analyze`): one model call with the framework text as system prompt and a JSON schema; returns a proposal (refined wording and alternatives, key results or milestones, obstacles and if-then plans, framework checks, the first next action with context, estimate and a due phrase). Code validates it: due and deadline phrases are resolved by `lh-time` (an absolute date written by the model is dropped), percentages in model text are dropped, KR numbers are only a proposal the user edits. Accept (with edits) updates the goal, adds the KRs and creates the next action in the task lists.
- **Reflection**: schedule by RRULE (goal override, else `nudges.reflection.cadence`, else the framework's cadence); `reflection_due` and `next_reflection` on every goal; questions from the framework (3 in the short format, more in the full one); answers stored with an optional model summary checked against the facts (no new numbers).
- **API** `/v1/goals*`, SSE `goals_changed`; **tools** gated by part `goals`: `goals_list` (read), `goal_checkin` (write, approval shows the computed progress), `goal_analyze` (read: stores a proposal only), `goal_reflect` (write); **CLI** `lh goals list|show|add|checkin|analyze|reflect|accept|delete`; **brief**: one line about goals behind schedule, stalled or due for a reflection, only while the part is on.
- **Desktop** (UI branch): «Цели» in the sidebar while the module and part are on, list with progress bars and trend (prototype goals.html), goal page (prototype goal.html) with KRs, check-in form, next action, analysis card with accept, reflection history and «Провести рефлексию».

Out of scope: horizons 4–5 (vision, principles), areas as entities, automatic KR sources (sheet, git, calendar), capacity check against the calendar, goal reminders by the scheduler (`goal_nudges` job), git copies `goals/<slug>/*.md`, lessons in memory, local-only privacy routing, per-goal reminder overrides.

## Capabilities

### New Capabilities
- `goals`: storage, progress math, frameworks, analysis, reflection schedule, API, events, tools, brief line, module gating.
- `cli-goals`: `lh goals …`.
- `desktop-goals`: Goals list and goal page in the desktop app.

### Modified Capabilities
None (`daily-brief` and `module-registry` are still open changes; the brief line and the gating are described here).

## Impact

`lhd`: `goals.rs` (service, pure progress/RRULE/validation), `goals_api.rs`, `store/goals.rs`, `tools/goals.rs`, `frameworks/*.md`, migration 11; `brief.rs` gains the goals line; `lib.rs` wiring. `lh-proto`: `goals` module; `BriefData.goals`. `lh-client`: goal calls. `lh-cli`: `goals.rs`. Desktop UI: goals pages, commands. No new dependencies.
