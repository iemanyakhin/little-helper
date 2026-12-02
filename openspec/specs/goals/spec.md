# goals Specification

## Purpose
Goals in the productivity module: storage, progress computed by code, reflection schedule, analysis by a goal framework, API, events, model tools and goals in the morning brief.

## Requirements

### Requirement: Goal storage and operations
The daemon SHALL create, read, edit and delete goals (`/v1/goals`, `/v1/goals/{id}`) with title, level (`life|year|quarter|project`), area (`personal|work`), framework (`project_planning|smart|okr|woop|twelve_week`), why, status (`active|paused|done|dropped`) and a target date resolved by code from an ISO date or a phrase, and SHALL manage key results (metric or milestone). Unknown values SHALL be refused with 400 `invalid_request`; data SHALL be kept when the module or part is off.

#### Scenario: Goal with a phrase target date
- **GIVEN** the clock is 2026-12-01 09:48 Europe/Moscow
- **WHEN** a client creates «Пробежать полумарафон» with framework `smart` and target «к маю»
- **THEN** the goal is active, its target date is computed by code (a May 2027 date) and its start date is 2026-12-01

#### Scenario: Invalid goal refused
- **WHEN** a client creates a goal with framework `woop2` or a metric key result without a target
- **THEN** the answer is 400 `invalid_request`

### Requirement: Progress computed by code
The daemon SHALL compute key result fractions linearly from start to target (clamped to 0..1; a milestone is 1 when done), the goal percent as their mean (else the share of done linked actions), the expected percent from elapsed time, a schedule `on_track`, `behind` (over 5 points below expected) or `no_target`, the trend of the last 5 check-ins, `stalled` after `nudges.stalled_after_days` without movement and `needs_next_action`.

#### Scenario: Linear and clamped key result progress
- **WHEN** a metric goes from 0 to 21 and its current value is 12, then 25, then −3
- **THEN** its fraction is 12/21, then 1, then 0, and a decreasing metric 90 → 80 at 85 is 0.5

#### Scenario: Behind schedule against elapsed time
- **GIVEN** a goal started 2026-12-01 with target 2027-05-01 and one metric at 10 %
- **WHEN** the clock is 2027-02-01
- **THEN** the expected percent is about 37 and the schedule is `behind`; after a check-in to 40 % it is `on_track`

#### Scenario: Trend of the last check-ins
- **WHEN** the last check-ins of a metric are 5, 6, 8
- **THEN** the trend is `up`; with 8, 6 it is `down`; with one check-in it is absent

#### Scenario: Stalled after days without movement
- **GIVEN** `nudges.stalled_after_days` is 7 and a goal's last check-in was 8 days ago
- **THEN** the goal is `stalled`; after a new check-in it is not

#### Scenario: Goal without a next action
- **WHEN** an active goal has no next action and no open action in its linked projects
- **THEN** it has `needs_next_action: true`; after linking an open next action it is false

### Requirement: Reflection schedule and reflections
The daemon SHALL compute the next reflection date from an RRULE subset (`DAILY|WEEKLY|MONTHLY`, `INTERVAL`, `BYDAY`, `BYMONTHDAY`): the goal's override, else `nudges.reflection.cadence`, else the framework's cadence; mark `reflection_due` from that day; give the framework's questions; and store reflections with a model summary that SHALL contain no numbers absent from the facts.

#### Scenario: Weekly reflection on the framework's day
- **GIVEN** a `woop` goal started on Tuesday 2026-12-01 (cadence `FREQ=WEEKLY;BYDAY=FR`)
- **THEN** the next reflection is Friday 2026-12-04; after a reflection on 2026-12-04 it is 2026-12-11; an unsupported rule such as `FREQ=YEARLY` is refused

#### Scenario: Reflection with a summary
- **WHEN** a client posts answers to the questions and the model summarizes them without new numbers
- **THEN** the reflection is stored with its answers and summary and the next reflection moves on

#### Scenario: Summary with an invented number
- **WHEN** the model's summary contains a number that is in neither the answers nor the facts
- **THEN** the reflection is stored without a summary and with a warning

### Requirement: Analysis by the framework
`POST /v1/goals/{id}/analyze` SHALL make one model call with the framework's method as the system prompt and a JSON schema, and store the validated proposal. Dates SHALL be resolved by `lh-time` from phrases; an absolute date written by the model or text with a percentage SHALL be dropped with a warning. Accept SHALL apply the wording, target, if-then plans and key results and create the next action in the goal's project; reject SHALL mark it rejected.

#### Scenario: Proposal validated by code
- **GIVEN** the clock is Tuesday 2026-12-01
- **WHEN** the model proposes the next action «Записаться на забег» due «в субботу», another field with «2026-12-05» as due and an obstacle with «прогресс 40%»
- **THEN** the proposal's next action is due 2026-12-05 resolved from «в субботу», the absolute date and the percentage text are dropped with warnings

#### Scenario: Accept creates the next action
- **WHEN** the user accepts the proposal with an edited key result target
- **THEN** the goal has the key results, a linked project and the next action as an open task item; the proposal is `accepted`

### Requirement: Goals API, events and gating
The daemon SHALL serve `/v1/goals` (list with progress, filter by status), the goal detail (key results with progress, check-ins, next action, analyses, reflections, questions), and SSE `GET /v1/goals/events` (`goals_changed`) for every write. Writes and analysis SHALL be refused with 409 `module_disabled` while module `productivity` or its part `goals` is off; reads SHALL keep working.

#### Scenario: Part off refuses writes
- **GIVEN** the module is on and `modules.productivity.goals` is false
- **WHEN** a client creates a goal or posts a check-in
- **THEN** the answer is 409 `module_disabled`, and `GET /v1/goals` still answers

#### Scenario: Events for writes
- **WHEN** a client creates a goal and posts a check-in
- **THEN** `goals_changed` events with `created` and `updated` arrive

### Requirement: Goal tools
The agent SHALL have `goals_list` (read), `goal_checkin` (write; the approval shows the key result, old and new value and the progress computed by code), `goal_analyze` (read; stores a proposal) and `goal_reflect` (write), scoped to part `goals` and hidden while it is off.

#### Scenario: Check-in through the agent
- **WHEN** the model calls `goal_checkin` for a metric
- **THEN** the approval names the goal, the key result, the old and new value and the new percent; after approval the value is stored

#### Scenario: Tools hidden while the part is off
- **WHEN** part `goals` is off
- **THEN** the model request lists none of the goal tools

### Requirement: Goals in the morning brief
The morning brief SHALL carry the active goals that are behind schedule, stalled or due for a reflection, rendered as one line, only while part `goals` is on.

#### Scenario: Brief names a goal behind schedule
- **GIVEN** a goal that is behind schedule
- **THEN** the brief data lists it and the plain text has one «Цели:» line; with part `goals` off neither appears
