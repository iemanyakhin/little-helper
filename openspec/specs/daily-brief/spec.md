# daily-brief Specification

## Purpose
The morning brief and the daemon's persistent daily job scheduler: facts computed by code, phrasing by a model with a plain-text fallback, quiet days and hours, storage, API and delivery channels.

## Requirements

### Requirement: Persistent daily jobs
The daemon SHALL run the jobs that have an implementation (`morning_brief`) daily at a local time in the user's zone (`time.tz`). Each job SHALL have a row in `lh.db` with the schedule it was planned from, the next run and the last run's time and status (`ran`, `failed`, `skipped_missed`, `skipped_off`). A new job, or one whose time or zone changed, SHALL be planned for the first occurrence after now. `GET /v1/scheduler/jobs` SHALL list the jobs.

#### Scenario: Scheduled at the brief time
- **GIVEN** the clock is 2026-12-01 08:00 Europe/Moscow and the productivity module is on
- **WHEN** the scheduler ticks, then ticks at 08:59, at 09:00:30 and again
- **THEN** the job shows schedule `daily 09:00 Europe/Moscow` and next run `2026-12-01T09:00:00+03:00`, nothing runs at 08:59, the brief is built once at 09:00:30 with trigger `scheduled`, and the next run is `2026-12-02T09:00:00+03:00`

#### Scenario: Jobs survive a restart
- **GIVEN** the job was planned for 09:00 and the daemon was stopped before that
- **WHEN** the daemon starts again at 09:30 the same day and the scheduler ticks
- **THEN** the brief is built once

### Requirement: Wall-clock ticks
The daemon SHALL compare the wall clock with each job's next run at least every 30 seconds, so a run that came due while the computer slept or the daemon was stopped is noticed within 30 seconds of wake or start.

#### Scenario: Noticed on the next tick
- **WHEN** the clock jumps past the next run (a wake from sleep) and the scheduler ticks
- **THEN** the job is decided on that tick (see "Missed runs")

### Requirement: Daylight saving time
A local time inside a DST gap SHALL run at the same offset after the gap; a local time that occurs twice SHALL run once, at its first occurrence.

#### Scenario: DST gap and fold
- **WHEN** a job at 02:30 Europe/Berlin is planned over 2026-03-29 and over 2026-10-25
- **THEN** on 2026-03-29 it runs at 03:30 CEST, and on 2026-10-25 it runs at the first 02:30 and next on 2026-10-26

### Requirement: Missed runs
A due job SHALL run once for its latest occurrence at or before now when that occurrence is at most 5 minutes old, or when it is on the same local day and the current time is before the start of the quiet hours; otherwise that occurrence SHALL be skipped (`skipped_missed`). Several missed occurrences SHALL give at most one run.

#### Scenario: Missed run after sleep
- **GIVEN** the brief is planned for 2026-12-01 09:00 Europe/Moscow
- **WHEN** the computer wakes at 22:00 that day, and later wakes on 2026-12-04 at 13:00
- **THEN** the first wake skips the brief (`skipped_missed`, no brief), the second builds exactly one brief, for 2026-12-04

### Requirement: Module state of jobs
A job SHALL run only while its module (and part, if any) is enabled; a due job of a disabled module SHALL be recorded as `skipped_off` and planned for its next occurrence, without touching the module's data.

#### Scenario: Module off skips the job
- **WHEN** the productivity module is off and the brief time passes
- **THEN** the job is `skipped_off`, `active` is false in `/v1/scheduler/jobs` and no brief is stored

### Requirement: Brief time
The brief SHALL run at `modules.productivity.brief_time` (`HH:MM`, validated) or, when it is unset, at the end of the quiet hours (`nudges.quiet_hours.to`). A brief time inside the quiet hours SHALL move to their end.

#### Scenario: Brief time from settings
- **GIVEN** `brief_time` is `10:15` and the clock is Saturday 2026-12-05 08:00 Europe/Moscow
- **WHEN** the job is planned, then `brief_time` is changed to `07:00`
- **THEN** the next run is first 10:15 and then 09:00 (the end of the quiet hours) the same day

### Requirement: Quiet days
Quiet days (`nudges.quiet_days`) SHALL still get the brief; its facts SHALL mark the day as quiet and its text SHALL say that only the brief comes that day.

#### Scenario: Quiet day still gets the brief
- **WHEN** the brief runs on Saturday with the default quiet days
- **THEN** the brief is built, `quiet_day` is true and its text says that the day is quiet

### Requirement: Reminder admission
A reminder SHALL be admitted only outside quiet days and quiet hours and while fewer than `nudges.daily_limit` reminders went out that day; otherwise it SHALL be held for the next brief. The brief SHALL NOT count against the daily limit.

#### Scenario: Reminders held back
- **WHEN** a reminder is due at 22:00 on a Tuesday, at 12:00 on a Saturday, or at 12:00 on a Tuesday after 3 reminders that day
- **THEN** each is held for the next brief, while one at 12:00 on a Tuesday with none sent goes now

### Requirement: Brief facts computed by code
A brief SHALL be built for a local date from facts gathered by code: the day's calendar events from the calendar cache (cancelled ones dropped, with `connected` and `stale` flags), open next actions overdue and due that day, waiting items whose follow-up is that day or passed, up to 5 more next actions in the "what now" order not listed above, active projects without a next action, the Inbox count and whether the day is quiet.

#### Scenario: Facts computed by code
- **GIVEN** the clock is 2026-12-01 08:00 Europe/Moscow, a connected calendar with "Планёрка" 10:00–11:00 and a cancelled meeting that day, an action due 2026-11-30, an action due 2026-12-01 18:00, an action without a date, a waiting item for "Олег" with follow-up 2026-11-29 and an active project without actions
- **WHEN** a client posts `/v1/briefs`
- **THEN** the brief for 2026-12-01 (`tue`) lists only "Планёрка" in the calendar, the first action as overdue, the second as due today, the waiting item to follow up, the undated action as suggested and the project as stalled

### Requirement: Plain text
Code SHALL write a plain Russian text of the facts, with dates and times in the user's zone; it SHALL say when no calendar is connected or a calendar source is unavailable, and an unreadable calendar with nothing cached for the day SHALL be reported as unreadable, never as a day without events.

#### Scenario: Plain text without a model
- **WHEN** no model is set and a brief is built for the facts above
- **THEN** `source` is `template`, `fallback` says no model is set, and the text starts with "Сводка на вторник, 1 декабря." and has "Отправить отчёт — до 18:00", "Олег: Прислать смету — контроль 29 ноября" and "Календарь не подключён."

#### Scenario: Unreadable calendar is not an empty day
- **GIVEN** a connected EventKit calendar with a meeting at 13:00 that a brief at 08:41 showed
- **WHEN** the scheduled brief runs at 09:00, after the cache expired, while the system store sees no calendars
- **THEN** the brief shows the cached meeting with `stale: true` and says some calendars are unavailable; for a day with nothing cached it says the calendar could not be read instead of «Событий нет»

### Requirement: Brief for another date
A brief for a date other than today SHALL be computed as of the brief time of that date. A date SHALL be `YYYY-MM-DD`; anything else SHALL get 400 `invalid_request`.

#### Scenario: Brief for another date
- **WHEN** a client posts `/v1/briefs {"date": "2026-12-03"}` on 2026-12-01
- **THEN** the facts are as of `2026-12-03T09:00:00+03:00`, both dated actions are overdue, the calendar has that day's events, and `2026-13-01` or `завтра` gets 400 `invalid_request`

### Requirement: Phrasing by the model
The daemon SHALL ask the model (`modules.productivity.brief_model`, else `default_model`) to rewrite the plain text in the tone `nudges.tone`, with a system prompt that carries the tone's style and forbids changing facts, computing dates, and shaming or pressuring the user.

#### Scenario: Phrased by the model in the set tone
- **GIVEN** `nudges.tone` is `business`
- **WHEN** a brief is built and the model answers with a text whose numbers are all in the facts
- **THEN** the system prompt names the business tone and forbids shame, the user message has the plain text, and the brief has `source: model`, the model address and the model's text

### Requirement: Phrasing fallback
The model's answer SHALL be used only when it is not empty and every number in it occurs in the plain text. Otherwise, with no model, or when the model fails or does not answer within 60 seconds, the plain text SHALL be the brief and the reason SHALL be stored in `fallback`.

#### Scenario: Model text with a changed time is not used
- **WHEN** the model answers "Отчёт отправить до 17:30." while the facts say 18:00
- **THEN** the brief has `source: template`, the plain text, and a `fallback` naming the unknown numbers

#### Scenario: Model failure gives the plain text
- **WHEN** the model call fails with a network error
- **THEN** the brief has `source: template` and `fallback` with the error

### Requirement: Brief storage and events
Every brief SHALL be stored in `lh.db` with its facts, text, tone, source, trigger (`scheduled` or `manual`) and deliveries, and announced with an SSE event `brief_ready {id, date, trigger}` on `GET /v1/briefs/events`.

#### Scenario: Stored and announced
- **WHEN** a client listens on `/v1/briefs/events` and a brief is built
- **THEN** the listener gets `brief_ready` with its id and trigger `manual`, and `/v1/briefs/today` and `/v1/briefs/{id}` return it

### Requirement: Brief API
The API SHALL offer `POST /v1/briefs {date?}` (201), `GET /v1/briefs?date=&limit=` (newest first), `GET /v1/briefs/today` (the newest brief of today, 404 when none) and `GET /v1/briefs/{id}` (404 when unknown). Building a brief SHALL need the productivity module (409 `module_disabled`); reading stored briefs SHALL work with it off.

#### Scenario: Module off
- **WHEN** a brief exists and the module is turned off
- **THEN** `POST /v1/briefs` answers 409 `module_disabled` and `GET /v1/briefs` still lists the brief

#### Scenario: Unknown brief
- **WHEN** a client reads `/v1/briefs/nope`
- **THEN** the answer is 404 `not_found`

### Requirement: Delivery channels
The app SHALL always get the brief (storage and event). When `nudges.channels` contains `telegram` the brief SHALL also be sent through the Telegram channel; until the bot is set up that channel SHALL fail with a reason, stored in the brief's deliveries without failing the brief.

#### Scenario: Telegram delivery behind a channel
- **GIVEN** `nudges.channels` is `[app, telegram]`
- **WHEN** a brief is built with the built-in Telegram stub, and again with a working channel
- **THEN** the first brief has a `telegram` delivery `failed` with a reason mentioning Telegram, the second `delivered` and the channel received the brief's text

### Requirement: Fresh calendar for scheduled briefs
The scheduled brief and the Telegram `/brief` SHALL read the day's calendar from the sources, not the cache, including the blind-store retry; a source that still fails gives the cached events marked stale as before.

#### Scenario: Scheduled brief bypasses the cache
- **GIVEN** today's calendar was read a minute ago and an event was added since
- **WHEN** the scheduled brief is built
- **THEN** the brief lists the new event

### Requirement: People with open waiting items
With the productivity module on, the brief SHALL list persons with open waiting items under «Ждём от людей» as «• name — count», most first.

#### Scenario: Brief names people with waiting items
- **WHEN** «Олег» has one open waiting item and a brief is made
- **THEN** its text has «Ждём от людей» and «Олег — 1»
