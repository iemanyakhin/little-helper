## Context

B7 of phase 3, after B5 (ranking, stalled projects) and B6 (calendar cache). The registry declares jobs (`morning_brief`, `weekly_review`, `goal_nudges`) but the daemon has no scheduler. The rules come from concept §5.13–5.15: the brief has the calendar, due dates and 3–5 actions; quiet hours 21:00–09:00 and quiet days (weekend) with only the brief; at most 3 reminders a day; held-back reminders go to the next brief; schedule and limits are computed by code in the user's zone, the model only phrases text in the chosen tone; no shame or pressure in any tone. The Mac sleeps at night, so a 09:00 job often finds the machine asleep.

## Goals / Non-Goals

Goals: a small, persistent, testable scheduler; a brief whose facts are computed by code and testable with a fixed clock; model phrasing that cannot change a date; delivery to the app now and to Telegram once the bot exists.

Non-goals: a general cron (RRULE per job), reminder jobs, a desktop screen, the Telegram bot, weekly review.

## Decisions

1. **Scheduler in `lhd`, jobs in code.** `scheduler::JOBS` lists jobs that have an implementation, each with its module, part and kind (`Brief` or `Reminder`). Declared jobs without an implementation are not run. A crate of its own is not worth it yet; the task code stays in `lhd` like B5.

2. **Persistence.** `scheduler_jobs(id, schedule, next_run_us, last_run_us, last_status, last_error, updated_at)`. `schedule` is the key the next run was computed from (`daily 09:00 Europe/Moscow`); when the current key differs (time or zone changed) the job is re-planned from now. A new job is planned from now, so the first daemon start after 09:00 does not produce a brief; `lh brief --now` does.

3. **Ticks, not timers.** A loop ticks every 30 s and compares the wall clock (the injected `Clock`) with `next_run_us`. Tokio timers use a monotonic clock that may not advance while macOS sleeps; comparing wall time on every tick notices a wake within 30 s. No sleep/wake notification API is needed, so the code stays portable. One tick at a time (mutex). Tests call `Scheduler::tick()` with a moved clock; the loop runs only when `Options::with_scheduler()` is set (only `lhd`'s `main`), so existing tests that move the clock never trigger model calls.

4. **Time computation.** Local date + `HH:MM` → instant via `TimeZone::to_ambiguous_timestamp(..).compatible()`: a time inside a DST gap runs at the same offset after the gap (02:30 → 03:30), a time that occurs twice runs at the first one, and the next run is computed strictly after the last one, so it runs once. The brief time is `modules.productivity.brief_time` or the end of the quiet hours; a time inside the quiet hours moves to their end (the brief is the one message allowed early, so it waits for the quiet hours to end rather than ignoring them).

5. **Missed-run policy.** When `now >= next_run`, the decision is made for the latest occurrence at or before now: within 5 minutes → run; same local day and before the start of the quiet hours → run late; otherwise skip. So after three days asleep there is one brief (today's, if it is not evening yet), never a stack of old ones. Every outcome (`ran`, `failed`, `skipped_missed`, `skipped_off`) is stored, and the next run is planned after now. A job whose module or part is off is `skipped_off` (no data is touched).

6. **Reminder admission.** `admit_reminder(now, nudges, sent_today)` returns `Now` or `ToBrief` (quiet day, quiet hours, daily limit). No reminder job exists yet; the rule lives with the scheduler so the first reminder job uses it, and the brief is exempt from the limit by kind.

7. **Brief facts by code.** `brief::build(as_of, facts, quiet_day)` is pure. For a day other than today the facts are computed as of the brief time of that day. Sections: calendar of the day (`Calendar::events` with the 15-minute cache; a failing source gives the cached events and `stale`; cancelled events dropped; not connected is said), overdue next actions, next actions due that day, waiting items whose follow-up is that day or passed, up to 5 next actions from `lists::rank` that are not already listed, stalled projects from the same ranking, Inbox count. Dated sections are not capped in data; the text shows 10 lines per section and "…и ещё N".

8. **Plain text and phrasing.** `brief::render` writes the Russian plain text (weekday in the accusative after «на», dates as «1 декабря», times as `HH:MM` in the user's zone). The model gets a system prompt with the tone's style fragment (neutral, supportive, business, coach — built-in strings in this change) and the rules (only the given facts, do not change or compute dates or numbers, never shame or pressure), and the plain text as the user message; reasoning off, 60 s timeout. Post-check: the answer must not be empty and every digit sequence in it must occur in the plain text. This is a cheap, strict guard: the model may reorder and rephrase but cannot introduce a date, a time or a count. Any failure keeps the plain text, records `fallback` with the reason, and the brief is still delivered.

9. **Storage and delivery.** `briefs(id, date, created_at, body JSON)`; several briefs per day are kept (scheduled and manual), the newest is "today's". Delivery to the app is the stored row plus SSE `brief_ready {id, date, trigger}` on `/v1/briefs/events`. Other channels implement `BriefChannel::send(&Brief)`; `Options::telegram` defaults to `TelegramStub`, which fails with a reason. The result per channel is stored in `deliveries`. Telegram is tried only when `nudges.channels` contains `telegram`.

10. **Module gate.** Building a brief (API, CLI, job) needs the productivity module on (409 `module_disabled`); reading stored briefs and jobs works with it off, like the lists.

## Risks / Trade-offs

- The number check rejects a phrasing that spells a number in words or adds an ordinal; the plain text is then used. Acceptable: correctness of dates first.
- The brief text is Russian only; the user writes Russian. An English template can follow a language setting.
- A tick runs the brief inline; a slow model delays other jobs up to 60 s. There is one job now.
