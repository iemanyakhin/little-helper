## ADDED Requirements

### Requirement: Plan data computed by code
The daemon SHALL serve `GET /v1/plan` for a workspace project, a task project or a goal with bars, milestones, dependency links, weekly loads and the critical chain, all computed by code against the daemon clock and the user's zone. The plan SHALL need the productivity module.

#### Scenario: Plan of a task project
- **WHEN** the plan of «Ремонт кухни» with three items and a milestone «Кухня готова» on 20 Dec is read
- **THEN** each item has its bar, the milestone is on 20 Dec and can be dragged, and there is no critical chain

#### Scenario: Plan errors
- **WHEN** the plan of an unknown project is read, no scope is given, or a plan change sends a phrase instead of a date
- **THEN** the answers are 404, 400 and 400

### Requirement: Bar rules
A bar of an open item SHALL start on its planned start, else its «отложить до» date, else today, and SHALL last its estimate in 8-hour days, else until its due date, else one day. Items in Someday, Reference or Trash SHALL not be shown.

#### Scenario: Bars from planned start, defer or today
- **WHEN** the plan of a project is read on 2026-12-01 with an item planned from 3 Dec with a 16 h estimate, an item due 9 Dec without estimate and an item without dates
- **THEN** their bars are 3–4 Dec (`planned`), 1–9 Dec (`today`) and 1–1 Dec, and Someday items have no bar

### Requirement: Lag and weekly overload
Each bar SHALL carry its lag in days: for an open item past its due date the days since that date (its bar runs until today, status `overdue`), otherwise the days its end is after its due date. The plan SHALL list weekly loads: the estimated hours of every open item of every project spread evenly over the days of its bar from today on, the part of this plan, the hours of busy meetings, the capacity `nudges.weekly_capacity_h` (default 30 h) and whether the week is over it.

#### Scenario: Lag is computed by code
- **WHEN** an item planned from 8 Dec for 3 working days is due 9 Dec, and another was due 27 Nov, on 2026-12-01
- **THEN** the first has lag 1 and the warning `late`, the second is `overdue` from 27 Nov to today with lag 4

#### Scenario: Weekly overload against the capacity
- **WHEN** this plan has 16 h estimated on 2–3 Dec, another project has 4 h on 8 Dec, and the capacity is 10 h
- **THEN** the week of 30 Nov has 16 h, all from this plan, and is over; the next week has 4 h, none from this plan, and is not

### Requirement: Plan changes with undo
`PATCH /v1/plan/tasks/{id}` SHALL set an open item's planned start and/or due date (`YYYY-MM-DD` only; the due date not before the start). Each plan change (dates, links, milestones, key result dates) SHALL answer with a one-line summary and an undo id that `POST /v1/undo/{id}` takes back within 60 minutes, unless the record changed again (409 `undo_conflict`). Dragging a bar SHALL move its start and due date together; dragging its right edge SHALL change only the due date.

#### Scenario: Dragging a bar moves start and due together
- **WHEN** the bar of an item due 10 Dec is dragged to start on 8 Dec with the due date 17 Dec, and the change is undone
- **THEN** the item has planned start 8 Dec and due 17 Dec, the undo entry belongs to no conversation, and after the undo the item has no planned start and is due 10 Dec again; an older undo after later changes answers 409 `undo_conflict`

#### Scenario: Dragging the edge changes only the due date
- **WHEN** the right edge of an item planned from 3 Dec is dragged to 11 Dec, and then a change sends a due date before the start
- **THEN** the planned start stays 3 Dec and the due date is 11 Dec; the second change is refused with 400

### Requirement: Dependencies
An item MAY wait for other items (`blocked_by`). Adding a dependency that closes a loop SHALL be refused with 409 `dependency_cycle`. An open item waiting for an open item SHALL be marked `blocked`; one that starts on or before that item's end SHALL get the warning `starts_before_blocker`. The plan SHALL draw confirmed links as arrows.

#### Scenario: A dependency loop is refused
- **WHEN** «Покраска» waits for «Замер», «Плитка» waits for «Покраска», and then «Замер» is linked to wait for «Плитка»
- **THEN** the last link is refused with 409 `dependency_cycle`, the plan has two links and a critical chain of three bars, and removing a link can be undone

#### Scenario: Blocked items are warned
- **WHEN** an item starting today waits for an item that ends on 3 Dec
- **THEN** its warnings are `blocked` and `starts_before_blocker`

### Requirement: Critical chain
The critical chain (the longest chain of linked bars by days) SHALL be computed only when the plan has links, and the desktop SHALL offer it only in Extended mode.

#### Scenario: Critical chain only with dependencies
- **WHEN** a plan has linked bars, and the same plan without links
- **THEN** the first has a critical chain of the linked bars, the second none; in Simple mode the desktop shows no critical chain toggle, in Extended mode it marks the chain's bars

### Requirement: Model-inferred links need confirmation
The tool `plan_link_propose` SHALL store a dependency the model inferred as a proposal without changing the items and without an approval card. The plan SHALL list proposals with status `proposed` (drawn dashed), without warnings or a critical chain from them, until the user confirms (`/v1/plan/links/proposals/confirm`, then a dependency) or rejects it. A proposal that would close a loop or that already is a dependency SHALL be refused.

#### Scenario: Model-inferred links need confirmation
- **WHEN** the model calls `plan_link_propose` for «Плитка» waits for «Замер», and the user confirms it
- **THEN** before the confirmation the plan shows one `proposed` link and «Плитка» is not blocked; after it the link is `confirmed` and «Плитка» waits for «Замер»

#### Scenario: Proposals are checked and rejected
- **WHEN** a proposal would close a loop, and another proposal is rejected
- **THEN** the first answers 409 `dependency_cycle`; the rejected one is gone from the plan

### Requirement: Milestones, key results and meetings
Task projects SHALL have milestones (title, date, done). The plan SHALL show project milestones, key results (on their done date, else their own `due_date`, else the goal target), goal targets and calendar meetings bound to the plan's projects (by the meeting rules of reflection-flows) with their time. Project milestones and open key results SHALL be movable on the plan with undo.

#### Scenario: Milestones and key results move on the plan
- **WHEN** a milestone is moved from 5 to 7 Dec and undone, and a key result without a date gets 15 Dec and is undone
- **THEN** the milestone is on 7 Dec, then 5 Dec again; the key result is first on the goal target 31 Dec, then on 15 Dec, then on 31 Dec again; the goal plan has the goal's span bar and its target

#### Scenario: Calendar meetings as milestones
- **WHEN** the calendar has «Плитка для кухни: ремонт» on 2 Dec at 15:00 and other meetings that week
- **THEN** the plan of «Ремонт кухни» has that meeting as a milestone with its time, and the week's meeting hours count all busy meetings

### Requirement: Plan tab
The project page and the goal page SHALL have a tab «План» showing the plan: zoom week, month or quarter; today's line; overloaded weeks marked with the hours and the capacity; arrows for dependencies (proposed ones dashed with «Подтвердить» and «Отклонить»); adding milestones and dependencies. Every bar and milestone SHALL have an accessible name with its dates and state, and the tab SHALL have no serious accessibility violations in either theme.

#### Scenario: Bars, milestones, today line and overload
- **WHEN** the «План» tab of a goal is opened
- **THEN** each bar and milestone is listed with its name and dates, today's line is drawn, the overloaded week reads «30 ноя – 6 дек: 32 ч из 30 ч, встречи 3 ч — перегруз», one arrow is solid and one dashed

### Requirement: Editing on the plan tab
Bars SHALL be draggable by the body (start and due) and the right edge (due only); a focused bar SHALL move with ← → and its due date with Shift + ← →; each change SHALL show a toast «Сделано · …» with «Отменить»; a table view SHALL edit the same dates.

#### Scenario: Keyboard moves a bar with undo
- **WHEN** a focused bar is moved with → and then resized with Shift + →, and «Отменить» is pressed
- **THEN** the first change sends the start and the due date one day later, the second only the due date, and the undo is called

#### Scenario: Pointer drag of a bar
- **WHEN** the body of a bar is dragged three days to the right
- **THEN** its planned start and due date are sent three days later and «Отменить» puts them back

#### Scenario: Table view edits dates
- **WHEN** the table view is opened and a due date is changed
- **THEN** every bar has a row with its warnings and the new due date is sent

#### Scenario: Plan in both themes
- **WHEN** the plan tab is shown in the light and the dark theme, as a chart and as a table
- **THEN** there are no serious accessibility violations
