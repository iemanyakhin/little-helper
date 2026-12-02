## Why

Phase 3 (docs/plans/phase-3.md, item B7) closes the first task cycle of the "Productivity and goals" module with the morning brief (concept §5.13 step 4 "Reflect": calendar, due dates, 3–5 actions). B5 (`add-tasks-lists`) ranks next actions and flags stalled projects, B6 (`add-calendar-read`) caches the day's events, but nothing puts them in front of the user in the morning. The module registry (`add-module-registry-and-settings`) declares the job `morning_brief`, yet the daemon has no scheduler: nothing runs declared jobs. Concept §5.15 fixes the rules: code computes the schedule and the limits (quiet hours 21:00–09:00 in the user's zone, quiet days with only the brief, at most 3 reminders a day), the model only phrases the text in the tone from settings.

## What Changes

- **Scheduler in `lhd`**: jobs with an implementation (`morning_brief` now) get a persistent row in `lh.db` (migration `0008_brief.sql`, `scheduler_jobs`) with the next planned run computed in the user's zone by jiff (DST gaps and folds handled). A tick every 30 s compares the wall clock with it, so a sleeping Mac or a stopped daemon is noticed on wake. Missed-run policy: a due job runs once for its latest occurrence when that is within 5 minutes, or later on the same local day before the quiet hours start; anything older is skipped (several missed days give at most one run). A job of a module or part that is off is skipped. A change of the brief time or the zone re-plans. The background loop runs only in the `lhd` binary (`Options::with_scheduler`); tests tick by hand.
- **Quiet hours and limits in code**: the brief runs at `modules.productivity.brief_time` (new setting, `HH:MM`), by default at the end of the quiet hours; a time inside them moves to their end; quiet days still get the brief. A pure admission rule for reminders (quiet day, quiet hours, daily limit → held for the next brief) is ready for the reminder jobs that come later.
- **Daily brief**: code gathers the facts of a day (calendar events from the cache, cancelled ones dropped; overdue and due-today next actions; waiting items to follow up; up to 5 more next actions in the B5 "what now" order; stalled projects; the Inbox count; quiet day) and writes a plain Russian text from them. The model (`modules.productivity.brief_model`, else `default_model`) rewrites that text in the tone `nudges.tone`; its answer is used only when it is not empty and has no number the facts lack. Otherwise (no model, offline, timeout, failed check) the plain text is the brief and the reason is kept.
- **Delivery**: every brief is stored in `lh.db` (`briefs`) and announced over SSE (`brief_ready`); when `nudges.channels` has `telegram` it is also sent through a `BriefChannel` trait whose Telegram implementation is a stub (the bot token comes later) and the failed delivery is recorded.
- **Daemon API**: `POST /v1/briefs {date?}`, `GET /v1/briefs?date=&limit=`, `GET /v1/briefs/today`, `GET /v1/briefs/{id}`, `GET /v1/briefs/events`, `GET /v1/scheduler/jobs`.
- **CLI**: `lh brief [--now] [--date YYYY-MM-DD] [--json]`.

Out of scope: the Today screen in the desktop app (track A), the real Telegram bot (add-telegram), push notifications, reminder and weekly review jobs, goals in the brief, tone fragments as editable files (`tone/<name>.md`; built-in strings for now), time available until the next event, a brief in English.

## Capabilities

### New Capabilities
- `daily-brief`: scheduler, quiet hours and limits, brief facts, phrasing and fallback, storage, delivery, API.
- `cli-brief`: `lh brief`.

### Modified Capabilities
None (`settings` and `module-registry` are still in the open change `add-module-registry-and-settings`; the two new keys `modules.productivity.brief_time` and `brief_model` are described here).

## Impact

`lhd`: new `scheduler.rs`, `brief.rs`, `brief_api.rs`, `store/brief.rs`, migration 8; `lib.rs` builds and routes them, `Options` gains `telegram` and `run_scheduler`; `main.rs` turns the scheduler on; `settings.rs` gains and validates the two keys. `lh-proto`: `brief` module. `lh-client`: brief calls. `lh-cli`: `brief.rs` and the `brief` command. No new dependencies.
