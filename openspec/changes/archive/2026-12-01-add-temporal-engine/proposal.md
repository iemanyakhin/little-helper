## Why

Tasks, reminders, the calendar and the daily brief (Ф3) all depend on dates, and language models — especially small ones — get date arithmetic, weekdays, month ends and time zones wrong (concept §5.14, ADR 0003). The rule is: the model extracts, code computes. This change builds that engine and an evaluation set that proves it.

## What Changes

- New crate `lh-time`: "now" context for every model call (local time, weekday, ISO week, time zone, week start, working hours), a structured `TemporalExpr`, a deterministic resolver on `jiff` (IANA zones, DST), RRULE output for recurrences.
- Rule-based parser for common Russian and English expressions that runs before any model; the model is asked (structured output) only for spans the rules do not cover.
- Ambiguity handling: an ambiguous result is never guessed silently; it asks once and stores the answer as a user rule in memory (e.g. what "следующий четверг" means).
- Tools for the agent: `time_resolve` (text or expression → exact time), `time_add`, `time_diff`, `time_calendar` (days with weekdays for a range); `time_now` gets the same context format.
- Post-check of every answer: weekday/date pairs that do not match are corrected before the answer is committed.
- Evaluation set `temporal-ru-en` (≥ 500 cases, built from the 74 examples in little-helper-skills plus new ones) with a runner `lh eval temporal` reporting rule-only, model-only and full-pipeline accuracy.

Out of scope: tasks and reminders storage (`add-tasks-*`), calendar access (`add-calendar-read`), holidays/working calendars, local-model runs on the 8 GB machine.

## Capabilities

### New Capabilities
- `temporal`: now-context, expressions, resolver, parser, ambiguity rules, tools, answer post-check, evaluation.

### Modified Capabilities
None.

## Impact

New crate `lh-time` (deps: `jiff`, `serde`); `lhd` adds the context block, tools and post-check; `lh-cli` adds `lh eval temporal`; user rules stored as memory facts of kind `rule`.
