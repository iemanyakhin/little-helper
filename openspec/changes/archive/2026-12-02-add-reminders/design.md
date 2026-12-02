## Context

Concept §5.15 fixes the rules: code computes schedules and limits (quiet hours 21:00–09:00 in the user's zone, weekends brief-only, at most 3 reminders a day, held-back reminders go to the next brief, escalation off by default), the model only phrases in the chosen tone; §5.13 says explicit reminders work even with the productivity module off. The scheduler (`add-daily-brief`) ticks every 30 s against the wall clock and persists jobs; `admit_reminder` was written for this change. Telegram can send texts through `BriefChannel::send_text` (added by `add-tasks-weekly-review`).

## Goals / Non-Goals

Goals: every reminder kind through one tested policy; nothing lost over restarts or sleep, nothing sent twice; the explicit path independent of the module; APIs and events the desktop app can use.

Non-goals: UI, push, snooze, repeated or escalating reminders.

## Decisions

1. **Rows, not timers.** Every reminder is a row (`reminders`) with `due_us` (planned) and `next_us` (next attempt). The scheduler tick calls `Reminders::tick`: plan item reminders, then handle rows with `status in (scheduled, held)` and `next_us <= now`. Wall-clock comparison on each tick survives sleep, a restart re-reads the rows. A unique `dedupe` key makes planning idempotent and stops double delivery even if two ticks raced (one tick at a time anyway).

2. **Derived reminders are planned in a window** (from a day back to two days ahead of now): next actions with a due *time* (date-only ones are in the brief), waiting items with a follow-up *time*. The key is the item and its due value, so changing the due time plans a new reminder and the old one is cancelled as `changed` when it comes due (relevance check); changing the lead time does not remind twice.

3. **Relevance before delivery.** Explicit: always relevant. Action/waiting: the module is on and the item still has the same status and due value. Goal: part `goals` on, the goal still active and stalled. Otherwise `cancelled` with `changed` or `module_off`. This is also what "missed → deliver once if still relevant" means after sleep: a late reminder passes the same check and is marked `late`; its message names the planned time.

4. **Policy** (`decide`, pure, fixed-clock tests):
   - quiet hours → `held` until their end (`scheduler::next_after`, DST-safe); exception: an explicit reminder whose planned local time is itself inside the quiet hours and that is on time — the user asked for 22:30 on purpose;
   - explicit → deliver (no quiet days, no daily limit: the user asked for that moment);
   - nudges → folded into the brief on a quiet day (`quiet_day`), when `daily_limit` nudges were already delivered that local day (`daily_limit`), or when neither `app` nor `telegram` is a channel (`no_channel`); else deliver.
   Explicit reminders are not counted against the limit. A held nudge that comes out of the quiet hours on a quiet day is folded.

5. **Channels.** The app always gets explicit reminders and gets nudges when `app` is listed: the row is stored as delivered and an SSE `reminder` event carries it. Telegram gets «Напоминание: …» when `telegram` is listed (per goal: the goal's own channels). Failures are recorded per channel; there is no retry (escalation off).

6. **Goal reminders.** The job `goal_nudges` (kind `Reminder`, part `goals`) runs daily at 12:00 local (moved out of the quiet hours if needed) with the scheduler's missed-run rule. For each stalled active goal it checks the effective frequency (goal override, else `nudges.stalled_frequency`; `review_only` = none) against the last goal reminder's local date, writes the concept's neutral text by code and lets the brief model rephrase it in the effective tone (`phrase_with`, number check). The reminder is then delivered by the policy in the same tick.

7. **Explicit time resolution.** `clarify::edit_due` (rules only, memory time rules via `TimeCtx::prefs`) gives a date or a datetime; a date alone means the end of the quiet hours of that day. Without `when`, `split_phrase` strips «напомни (мне)» and takes the span from the first to the last temporal match as the phrase. The tool previews with default preferences (sync); the call resolves again with the user's rules.

8. **Brief folding.** `Briefs::data` adds folded reminders (newest 20, by time) to today's brief data; after a brief is stored they are marked `briefed`, so they appear once.

9. **Overrides storage.** `goal_nudges(goal_id, body)` keeps the goal's tone, frequency and channels as JSON beside the goals tables, so `add-goals` code stays untouched.

## Risks / Trade-offs

- A nudge held to 09:00 competes with the brief at 09:00; both go out (the brief is not a reminder). Acceptable, and configurable through `brief_time`.
- Late explicit reminders after a long sleep all arrive at once; they are what the user asked for.
- The goal job at a fixed 12:00 is not a setting yet; it can become one if users ask.
