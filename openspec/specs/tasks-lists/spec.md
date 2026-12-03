# tasks-lists Specification

## Purpose
Task lists of the productivity module: item and project operations, next actions by context, stalled projects, waiting and someday lists, «what now» ranking, change events and the agent list tools.

## Requirements

### Requirement: Task item operations
The daemon SHALL create, read, edit and delete task items (`POST /v1/tasks`, `GET|PATCH|DELETE /v1/tasks/{id}`). A due or defer date SHALL be given as an ISO date, an ISO datetime or a phrase that code resolves against the current time; an ambiguous phrase, an unknown list or a waiting item without a person SHALL be refused with 400 `invalid_request`. Contexts SHALL be normalized to one `@token` each.

#### Scenario: Add an action with a phrase due date
- **GIVEN** the clock is 2026-12-01 09:48 Europe/Moscow (Tuesday)
- **WHEN** a client creates "Купить подарок" with context "город" and due "в пятницу"
- **THEN** the answer is 201 with status `next`, context "@город" and due 2026-12-04, and `GET /v1/tasks/{id}` returns the same item

#### Scenario: Edit and delete
- **WHEN** a client patches an item with contexts ["Дом"], estimate 20 and due "", then deletes it
- **THEN** the patched item has context "@дом", estimate 20 and no due date, and after the delete `GET /v1/tasks/{id}` answers 404

#### Scenario: Invalid input refused
- **WHEN** a client creates an item with list `later`, an item with list `waiting` and no person, and an item with due "в следующий четверг" while that phrase is ambiguous
- **THEN** each answer is 400 `invalid_request`, the last one naming the candidate dates

### Requirement: Complete an item
`POST /v1/tasks/{id}/complete` SHALL set status `done` and the completion time, answer the item's project and whether that active project is now left without a next action (`project_stalled`), and SHALL change nothing for an item already done.

#### Scenario: Complete the last action of a project
- **GIVEN** an active project "Ремонт на кухне" whose only next action is "Позвонить мастеру"
- **WHEN** the action is completed at 2026-12-01T06:48:00Z
- **THEN** the item is `done` with `completed_at` within the second 2026-12-01T06:48:00Z and the answer has the project and `project_stalled: true`

#### Scenario: Complete twice
- **WHEN** a done item is completed again later
- **THEN** the answer is 200 and `completed_at` is unchanged

### Requirement: Defer an item
`POST /v1/tasks/{id}/defer {until}` SHALL set the date before which an open item is hidden from the next-action list and from "what now"; an empty `until` SHALL clear it. A deferred next action SHALL still count as its project's next action.

#### Scenario: Deferred until tomorrow
- **GIVEN** the clock is 2026-12-01 09:48 Europe/Moscow and a next action deferred "до завтра"
- **WHEN** the next-action list and "what now" are read, then the clock moves to 2026-12-02 09:00 and they are read again
- **THEN** the item is absent the first time (present with `deferred=true`) and present the second time

### Requirement: Move between lists
`POST /v1/tasks/{id}/move {list, waiting_on?}` SHALL move an item to `next`, `waiting`, `someday`, `reference` or `trashed`; `waiting` SHALL need a person; moving a done item SHALL reopen it and clear its completion time.

#### Scenario: Move through the lists
- **WHEN** a next action is moved to `waiting` with "Олег", then to `someday`, then completed, then moved to `next`
- **THEN** the item is in the waiting list with "Олег", then in the someday list, then `done`, then `next` with no completion time

#### Scenario: Waiting needs a person
- **WHEN** an item without a person is moved to `waiting` without `waiting_on`
- **THEN** the answer is 400 `invalid_request` and the item is unchanged

### Requirement: Project operations
The daemon SHALL create projects (`POST /v1/projects`, optionally with the first next action), read one with its items, edit its outcome and status, complete it, and delete it. An outcome equal (case-insensitive) to an active or someday project SHALL be refused with 409 `conflict`. Completing a project with `next` or `waiting` items SHALL be refused with 409 unless `force`, which completes those items too. Deleting a project SHALL keep its items without a project.

#### Scenario: Project with its first action
- **WHEN** a client creates the project "Отпуск в марте" with next action "Выбрать даты" and context "@компьютер"
- **THEN** `GET /v1/projects/{id}` returns the active project with one `next` item linked to it

#### Scenario: Duplicate outcome
- **WHEN** a client creates "отпуск в марте" while "Отпуск в марте" is active
- **THEN** the answer is 409 `conflict`

#### Scenario: Complete with open items
- **WHEN** a project with one next action is completed without `force`, then with `force`
- **THEN** the first answer is 409 `conflict` and after the second the project and its action are `done` with a completion time

#### Scenario: Delete keeps the items
- **WHEN** a project with one action is deleted
- **THEN** the action still exists without a project

### Requirement: Next actions by context
`GET /v1/lists/next` SHALL return non-deferred next actions grouped by context, groups sorted by name and items without a context in a last group without a name; an item with several contexts SHALL appear in each of its groups.

#### Scenario: Grouped by context
- **GIVEN** next actions "Позвонить Олегу" (@телефон), "Полить цветы" (@дом), "Подумать о планах" (no context) and "Ответить Ане" (@телефон, @компьютер)
- **WHEN** the list is read
- **THEN** the groups are @дом, @компьютер, @телефон and the unnamed group, and "Ответить Ане" is in both @компьютер and @телефон

### Requirement: Stalled projects
An active project without any `next` item SHALL be marked stalled in `GET /v1/lists/projects` (with its next-action and waiting counts) and listed in the "what now" answer.

#### Scenario: Stalled project flagged
- **GIVEN** active projects A with a next action, B with only a waiting item, C with only a deferred next action, and a someday project D without items
- **WHEN** the project list is read
- **THEN** only B is stalled, and B is the only project in `stalled_projects` of `GET /v1/now`

### Requirement: Waiting and someday lists
`GET /v1/lists/waiting` SHALL list waiting items by follow-up date (items without one last) with `overdue` set when the date is before today; `GET /v1/lists/someday` SHALL list someday items and someday projects.

#### Scenario: Waiting sorted and overdue
- **GIVEN** the clock is 2026-12-01 and waiting items with follow-up dates 2026-12-05, 2026-11-28 and none
- **WHEN** the waiting list is read
- **THEN** the order is 2026-11-28 (overdue), 2026-12-05, then the one without a date

#### Scenario: Someday items and projects
- **WHEN** an item is moved to `someday` and a project is created with status `someday`
- **THEN** the someday list has both

### Requirement: What now ranking
`GET /v1/now` SHALL rank non-deferred next actions by code (design §10): filter by context (items without one pass), available minutes and energy; order overdue, due today, due within 3 days, the rest, then by due date and age; return at most `limit` (default 5) with reasons, the total and the stalled projects. Unreadable filters SHALL give 400.

#### Scenario: Filter by context, time and energy
- **GIVEN** next actions "Позвонить Олегу" (@телефон, 10 min, low), "Позвонить в банк" (@телефон, 30 min, low), "Написать отчёт" (@компьютер, 10 min, low), "Обсудить бюджет" (@телефон, 10 min, high) and "Проверить почту" (no context, no estimate, no energy)
- **WHEN** a client asks `GET /v1/now?context=@телефон&time=15m&energy=low`
- **THEN** the actions are "Позвонить Олегу" and "Проверить почту" (with the reason "no estimate"), and the total is 2

#### Scenario: Due dates first, then age
- **GIVEN** the clock is 2026-12-01 09:48 Europe/Moscow and next actions created in this order: "без срока", "через неделю" (due 2026-12-08), "послезавтра" (due 2026-12-03), "сегодня" (due 2026-12-01), "просрочено" (due 2026-11-30)
- **WHEN** a client asks `GET /v1/now?limit=10`
- **THEN** the order is "просрочено", "сегодня", "послезавтра", "через неделю", "без срока", and the first has the reason "overdue since 2026-11-30"

#### Scenario: Unreadable filter
- **WHEN** a client asks `GET /v1/now?time=soon`
- **THEN** the answer is 400 `invalid_request`

### Requirement: Lists follow the module
Every write of this capability SHALL answer 409 `module_disabled` while the `productivity` module is off; reading lists, items, projects, "what now" and events SHALL work whatever the module state.

#### Scenario: Module off
- **GIVEN** a stored next action and the module off
- **WHEN** a client completes it and reads `GET /v1/lists/next`
- **THEN** the complete answers 409 `module_disabled` and the list has the item

### Requirement: Task change events
After every committed write the daemon SHALL publish `tasks_changed` (`created`, `updated` or `deleted`, kind `item` or `project`, the id and the object) on `GET /v1/tasks/events`; accepting a clarify card SHALL publish `created` for the new item.

#### Scenario: Events for writes
- **WHEN** a client follows the events, creates an item, completes it and deletes it
- **THEN** it receives `created`, `updated` (status `done`) and `deleted` for that item, in order

#### Scenario: Event from clarify accept
- **WHEN** a clarify card of kind `action` is accepted
- **THEN** a `tasks_changed` `created` event carries the new item

### Requirement: Storage upgrade
Migration 6 SHALL add the defer date to task items and the completion time to projects, keeping the items and projects stored by earlier versions.

#### Scenario: Items from an earlier version
- **GIVEN** a database at schema version 5 with a task item and a project
- **WHEN** the daemon opens it
- **THEN** the item and the project are listed unchanged, without a defer date or completion time

### Requirement: Agent list tools
The tools `tasks_now` and `tasks_list` (risk `read`) and `task_add` and `task_update` (risk `write`) SHALL belong to the `productivity` module. `task_add` and `task_update` SHALL run only after the user approves the exact item or change; dates SHALL be passed as phrases or ISO values and computed by code.

#### Scenario: Tools hidden while off
- **WHEN** the productivity module is off and a turn starts
- **THEN** the model request lists none of `tasks_now`, `tasks_list`, `task_add`, `task_update`

#### Scenario: What now through the agent
- **GIVEN** the module is on and next actions exist
- **WHEN** the model calls `tasks_now` with context "@телефон"
- **THEN** the tool result has the ranked actions with reasons

#### Scenario: Complete through the agent
- **WHEN** the model calls `task_update` with an item id and `done: true` and the user approves
- **THEN** the approval named the item and "complete", and the item is `done`

### Requirement: Waiting items link to a person
A waiting item SHALL get `waiting_person_id` when its `waiting_on` resolves exactly (no case-form or guess) to one person on save; `waiting_on` SHALL stay; changing `waiting_on` SHALL resolve again; `PATCH` with `waiting_person_id` SHALL link by id or exact name.

#### Scenario: Waiting items link to a person
- **WHEN** «Олег Иванов» (alias «Олег») exists and waiting items on «олег» and «Пётр» are created, then «Пётр» is added and linked by hand
- **THEN** the first is linked, the second is not until the patch, and the person page lists the open waiting item
