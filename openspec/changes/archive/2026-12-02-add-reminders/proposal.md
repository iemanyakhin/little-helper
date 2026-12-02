## Why

Phase 5 continues with reminders (concept §5.13 «Напоминания, сказанные явно, работают всегда», §5.15 «Настройки напоминаний: тон и частота»). The settings schema (`nudges`) exists since `add-module-registry-and-settings`, the scheduler and a tested but unused admission rule since `add-daily-brief`, the Telegram channel since `add-telegram-bot`, and the job `goal_nudges` is declared — but nothing reminds the user of anything: «напомни завтра в 10 позвонить Олегу» has no tool, an action due at 15:00 passes silently, and a goal without movement is only visible in the brief.

## What Changes

- **Explicit reminders** (work with the productivity module off): `POST /v1/reminders {text, when?}`; without `when` the time phrase is taken from the text by the temporal rules («завтра в 10 позвонить Олегу» → «завтра в 10» + «позвонить Олегу»); the moment is computed by code (`clarify::edit_due`, a day without a time means the end of the quiet hours); past or unreadable times are refused. Tool `reminder_add {text, when}` (risk `write`, not module-scoped): the approval card shows the computed moment and warns when it falls inside the quiet hours. CLI `lh remind <text…> [--at]`, `lh reminders [--all]`, `lh reminders cancel <id>`.
- **Nudges** (module on): action reminders for next actions with a due time (`nudges.action_reminders`: `at_time`, or `before` with `action_lead_min`; date-only actions stay in the brief), follow-ups of waiting items with a time, and goal reminders: the job `goal_nudges` (part `goals`, daily at 12:00) plans one reminder per stalled active goal when `stalled_frequency` (`weekly`, `every3_days`, `daily`; default `review_only` = none) is due. The plain goal text is code (the concept's neutral example); the model rephrases it in the tone and the number check keeps it honest.
- **One delivery policy in code** (`reminders::decide`, pure): inside the quiet hours a reminder waits for their end (an explicit one set inside them on purpose and on time goes out); explicit reminders ignore quiet days and the daily limit; nudges fold into the next brief on quiet days, at the daily limit (`nudges.daily_limit` delivered nudges per local day) or when no channel but the brief is set; escalation is off (each reminder goes out at most once, never repeated). Channels: the app (stored, SSE `reminder` on `/v1/reminders/events`) and Telegram when `nudges.channels` lists it.
- **Per-goal overrides**: `GET|PUT /v1/goals/{id}/nudges` with tone, frequency and channels.
- **Persistence and dedupe**: `reminders` table (migration `0013_reminders.sql`) with a unique key per source and moment (`explicit:<id>`, `action:<item>:<due>`, `waiting:<item>:<due>`, `goal:<goal>:<date>`); the scheduler tick (every 30 s) plans item reminders and delivers due ones, so a restart or a sleeping Mac loses none: a missed reminder is delivered once, marked late, if still relevant (the item still open with the same due time, the goal still stalled, the module still on); otherwise it is cancelled with the reason.
- **Brief**: folded reminders appear in the next brief («Напоминания:») and are then marked `briefed`.

Out of scope: the desktop notifications and the reminders screen (UI branch; tasks listed here), push to the phone, snooze, recurring explicit reminders, the «after 2 ignored reminders suggest a pause» option (`when_ignored`; escalation stays off), local-only routing of goal phrasing.

## Capabilities

### New Capabilities
- `reminders`: explicit reminders, nudges, delivery policy, persistence, API, tool, goal overrides, brief folding.
- `cli-reminders`: `lh remind`, `lh reminders`.

### Modified Capabilities
None (`daily-brief`, `goals`, `settings` are still open changes; the brief section and the `goal_nudges` job are described here).

## Impact

`lhd`: new `reminders.rs`, `reminders_api.rs`, `store/reminders.rs`, `tools/reminders.rs`, migration 13; `scheduler.rs` runs `goal_nudges` and ticks reminders, `quiet` is public; `brief.rs` shows folded reminders; `lib.rs` wiring. `lh-proto`: `reminders` module, `BriefData.reminders`. `lh-client`: generic `delete`. `lh-core`: catalog keys `reminder.*`, `cli.remind*`. `lh-cli`: `remind.rs`. No new dependencies.
