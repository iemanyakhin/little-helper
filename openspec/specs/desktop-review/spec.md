# desktop-review Specification

## Purpose
The weekly review in the desktop app: the review screen, the «review ready» notification and the review day and time in Settings.

## Requirements

### Requirement: Weekly review screen
The desktop app SHALL have a «Обзор» screen (while the part `weekly_review` is on) that starts or continues the review through `/v1/reviews*` and shows the intro, then one step at a time with «Шаг N из M». An entry's proposals SHALL be alternatives: accept sends `accept` (`next_action` only with a typed title, `defer` with the computed or a picked date), «Пропустить» skips them. «Шаг пройден» marks the step; «Завершить обзор» completes the review and shows its outcome.

#### Scenario: Review steps wizard
- **WHEN** the user opens «Обзор» with two next actions, a waiting item and a project without a next action, starts the review, marks step 1, accepts «Сделано» for one action, defers the other to a picked date, skips the waiting item, types a next action for the project and finishes on the last step
- **THEN** the app sent `review_step_done`, `review_accept` (no title, no date), `review_accept` with the picked date, `review_skip`, `review_accept` with the title, `review_complete`; the other proposals of the accepted entry are shown as decided; the outcome reads «закрыто 1 · перенесено 1 · новых действий 1 · пропущено 1»

### Requirement: Review ready notification
On `review_ready` from `/v1/reviews/events` the app SHALL show a system notification and an in-app toast that opens the «Обзор» screen.

#### Scenario: Review ready notification
- **WHEN** the daemon sends `review_ready` on `/v1/reviews/events`
- **THEN** the app shows a system notification «Пора еженедельного обзора» and an in-app toast whose «Открыть» opens the «Обзор» screen

### Requirement: Review day and time in Settings
Settings → «Модули» SHALL show, while the module is on, the morning brief time and, while the part `weekly_review` is on, the review day and time; each change SHALL write only its key (`modules.productivity.brief_time`, `review_day`, `review_time`) through the app's limited settings command, which refuses any other key.

#### Scenario: Review schedule settings
- **WHEN** the user picks Friday and types 17:00
- **THEN** the app writes `modules.productivity.review_day = fri` and `modules.productivity.review_time = 17:00`, and the settings command refuses a key outside its list such as `tools.fs.roots`
