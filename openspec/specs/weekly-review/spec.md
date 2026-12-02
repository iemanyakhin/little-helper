# weekly-review Specification

## Purpose
The weekly review: steps computed by code, proposals that change nothing until accepted, a stored outcome, a summary in the user's tone, one open review at a time, the weekly job and module gating.

## Requirements

### Requirement: Review steps computed by code
A weekly review SHALL consist of the steps `inbox`, `actions`, `waiting`, `projects`, `someday`, `calendar` and, while the part `goals` is on, `goals`, computed by code at start in the user's zone: Inbox items, next actions overdue or due within 7 days, waiting items, active projects without a next action, Someday, cached events of the next 7 days, active goals. Each step SHALL have a title and a question in the UI language.

#### Scenario: Steps computed by code
- **WHEN** on Sunday 2026-12-06 17:00 Moscow time the lists hold an action due 2026-12-01, one due 2026-12-09, one due 2026-12-25, a waiting item, a project without and one with a next action, a Someday item, an Inbox item and the calendar has events today, on 2026-12-08 and on 2026-12-20, with the part `goals` off, and the user starts a review
- **THEN** the steps are inbox, actions, waiting, projects, someday, calendar; actions lists the 2026-12-01 and 2026-12-09 ones; projects lists only the one without a next action; calendar lists only the 2026-12-08 event

#### Scenario: Goals step
- **WHEN** the part `goals` is on and an active goal has no next action
- **THEN** the review has a `goals` step whose entry says it has no next action and proposes `next_action`

### Requirement: Proposals change nothing until accepted
Entries SHALL carry proposals of kind `complete`, `defer` (a date computed by code, a week ahead by default), `drop` or `next_action` (needs a title). Starting a review SHALL change no item. Accept SHALL apply the proposal through the task and goal services and close the entry's other pending proposals; skip SHALL record the choice only. A proposal that is not pending SHALL refuse accept and skip (409 `conflict`); `next_action` without a title SHALL be refused (400).

#### Scenario: Proposals change nothing until accepted
- **WHEN** the user accepts `complete` on the overdue action, `defer` on the action due next week, `defer` with `date` 2026-12-10 on the waiting item, `next_action` with a title on the stalled project and `next_action` on the Someday item
- **THEN** the first is done, the second is due 2026-12-13, the waiting item's follow-up is 2026-12-10, the project has the new action, the Someday item is a next action, and a second accept of the first proposal is refused with 409

#### Scenario: Drop and skip
- **WHEN** the user accepts `drop` on an action and on a project and skips `complete` on another action
- **THEN** the action is trashed, the project is dropped and the skipped action is unchanged

### Requirement: Outcome is stored
A review SHALL be stored with its steps, every proposal's status (`pending`, `accepted`, `skipped`, `failed`), result and error, and counts of accepted, skipped, failed, completed, deferred, dropped and next actions. A step SHALL be markable as gone through; finishing SHALL mark the review `done` with its completion time and skip what is pending; a done review SHALL refuse changes.

#### Scenario: Outcome is stored
- **WHEN** the user accepts five proposals and finishes the review
- **THEN** the stored review is `done` with 5 accepted (1 completed, 2 deferred, 2 next actions) and `GET /v1/reviews/current` answers 404

### Requirement: Summary phrased by the model in the tone
Code SHALL write a plain summary (counts per step and the step questions) in the UI language; the brief model SHALL rewrite it in `nudges.tone` with the rule to keep every count and question and never shame or pressure. An empty answer, a number the summary lacks, no model, an error or a timeout SHALL keep the plain text and record the reason.

#### Scenario: Summary phrased by the model
- **WHEN** the tone is `coach` and the model answers with a text that uses only the summary's numbers, and later answers with an invented number
- **THEN** the first review's intro is the model's text (source `model`, tone `coach`), the second's is the plain text with the reason naming the number

#### Scenario: Plain text without a model
- **WHEN** no model is set
- **THEN** the intro starts with «Еженедельный обзор, 6 декабря.» and the reason says no model is set

### Requirement: One open review
Starting a review while an open one younger than 3 days exists SHALL return it (200); an older one, or `fresh`, SHALL mark the open one `abandoned` and create a new one (201). Reviews SHALL be listed newest first.

#### Scenario: Open review is continued
- **WHEN** the user starts a review twice, then four days later once more, then with `fresh`
- **THEN** the second call returns the first review, the third creates a new one and the first is `abandoned`, the fourth creates another; the list has three, newest first

### Requirement: Weekly review job
The job `weekly_review` SHALL run weekly at `modules.productivity.review_day` (default `sun`) and `review_time` (default `18:00`) in the user's zone, moved out of the quiet hours to their end, with the scheduler's persistence and missed-run rule, and be skipped while the part is off. A run SHALL prepare or continue the review (trigger `scheduled`), announce it over SSE `review_ready` and, when `nudges.channels` has `telegram`, send a short «Пора еженедельного обзора.» with counts and a hint.

#### Scenario: Scheduled review
- **WHEN** the scheduler ticks on Tuesday, then on Sunday at 09:00:30, then at 18:00:20, with Telegram in the channels
- **THEN** the job is planned `weekly sun 18:00 Europe/Moscow` for 2026-12-06 18:00; the Sunday morning tick runs only the brief; the evening tick runs the review once, the SSE stream gets `review_ready`, Telegram gets one text with «Пора еженедельного обзора.», the counts and `lh review`, and the next run is 2026-12-13 18:00

#### Scenario: Missed scheduled review
- **WHEN** the review day is Friday at 17:00 and the Mac sleeps from Friday 16:00 to Saturday 10:00, the part is off the next Friday, and the Mac wakes at 20:00 on the Friday after
- **THEN** the first is `skipped_missed` with no review, the second `skipped_off`, the third `ran`

### Requirement: Module or part off
Starting and changing reviews SHALL require the productivity module and its part `weekly_review` (409 `module_disabled`); stored reviews SHALL stay readable.

#### Scenario: Module or part off
- **WHEN** the part `weekly_review` is turned off after a review was started
- **THEN** starting and accepting answer 409 `module_disabled` and the stored review is still returned by `GET /v1/reviews/{id}`
