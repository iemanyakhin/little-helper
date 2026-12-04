## ADDED Requirements

### Requirement: Flows of a period
The daemon SHALL serve `GET /v1/flows` with the flows of a period computed by code: `period → area → project → activity kind` (view `activity`) or `period → project → goal` (view `goal`), measured in hours or counts. Activities SHALL be done tasks (hours by estimate, else 30 minutes), meetings (hours by duration), conversations with the assistant, goal check-ins and contacts with people (the last three in counts only).

#### Scenario: Flows of a period in hours and counts
- **WHEN** a week has meetings and done tasks in two projects, an unassigned meeting, conversations and contacts
- **THEN** in hours the flows go period → area → project → kind without conversations; in counts conversations and contacts appear; in the goal view a project linked to a goal flows into it and the rest into «Без цели»

#### Scenario: Flows of a week
- **WHEN** the week's flows are read with a done item of 16 h in «Ремонт кухни», the meeting «Плитка для кухни: ремонт» (2 h) and «Встреча #сайт» (1 h)
- **THEN** «Ремонт кухни» has 16 h of tasks and 2 h of meetings in the area of its goal, «Сайт» 1 h of meetings by its tag, and «Планёрка» and «Созвон» are unassigned

### Requirement: Periods and comparison
Periods SHALL be week, month, quarter, the 12-week cycle and a custom range; with `compare=previous` the period before SHALL be computed too.

#### Scenario: Periods
- **WHEN** periods are computed for 2026-12-03 with the week starting on Monday and a 12-week goal started on 5 Oct
- **THEN** the week is 30 Nov–6 Dec, the month December, the quarter 1 Oct–31 Dec, the cycle 5 Oct–27 Dec, a custom range with `to` before `from` is refused, and the month before March is February

#### Scenario: Compare two periods
- **WHEN** one item is done in the week of 30 Nov and one in the week of 7 Dec, and the flows of the second week are read with the comparison
- **THEN** both weeks total one item, and December totals two

### Requirement: Meeting rules
Meetings SHALL be bound to projects by rules, in this order: an explicit `#tag` (a tag rule or a project with that name), the same title, an attendee (email or name), a keyword, and the project's name in the title when exactly one project fits. Unbound meetings SHALL be listed as «Без проекта» with suggested projects. `POST /v1/flows/rules` SHALL store a rule that applies from then on.

#### Scenario: Meetings are bound to projects by rules
- **WHEN** rules exist for the title «Планерка», the attendee oleg@build.ru, the keyword «релиз» and the tag «дача»
- **THEN** «Планёрка», a call with Oleg@build.ru, «Обсудить релизы» and «Поездка #дача» go to their projects, «Плитка для кухни: ремонт» goes to «Ремонт кухни» by name, «Кофе» to none, and «Выбор плитки кухня» suggests «Ремонт кухни»

#### Scenario: A binding is remembered
- **WHEN** «Привязать» binds «Планёрка» to «Сайт» by title and «Созвон» by its attendee
- **THEN** both are no longer unassigned and count for their projects in the next read

### Requirement: People are counted, never named
Flows SHALL not contain names or addresses of people: contacts and attendees SHALL be numbers.

#### Scenario: People stay out of flows
- **WHEN** a meeting with the attendee «Олег» is unassigned
- **THEN** the flows show it with one attendee and contain neither the name nor the address

### Requirement: Observations on computed flows
`POST /v1/flows/observations` SHALL ask the brief model to phrase observations from the computed facts only, in the tone from settings; an answer with a number that is not in the facts, a failure or a period without activity SHALL give the plain text with `source: template`.

#### Scenario: Observations use computed numbers only
- **WHEN** the model answers with «99 ч» for a week of 16 h, and then with a text that uses only the facts' numbers
- **THEN** the first observation is the plain text with 16 h and `source: template`, the second the model's with `source: model`

### Requirement: Flows panels
«Итоги недели» SHALL show «Куда ушло время» and a goal's reflection «Куда шло время» (the goal view with that goal's flows highlighted): a Sankey with an accessible name and a table view, the period, the measure, the view, the comparison, the unassigned meetings with «Привязать» and «Наблюдения». The panels SHALL have no serious accessibility violations in the light and dark themes.

#### Scenario: Sankey of the week in the review
- **WHEN** the weekly review is opened
- **THEN** a Sankey named «Потоки за 30 ноя – 6 дек 2026» with the total «Всего: 20 ч» is shown and can be switched to a table

#### Scenario: Controls go to the daemon
- **WHEN** the measure, view, period and comparison are changed
- **THEN** the flows are read again with them and the period before is shown

#### Scenario: Bind from the panel
- **WHEN** «Привязать» is pressed for «Планёрка» with its suggested project
- **THEN** a title rule for «Сайт» is stored and the meeting leaves the list

#### Scenario: Flows in goal reflection
- **WHEN** a goal page is opened
- **THEN** «Куда шло время» reads the month's goal view for that goal

#### Scenario: Flows in both themes
- **WHEN** the review's flows with the comparison are shown in the light and the dark theme
- **THEN** there are no serious accessibility violations
