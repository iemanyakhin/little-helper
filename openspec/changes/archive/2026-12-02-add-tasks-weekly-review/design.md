## Context

Concept §5.13 step 4 describes the weekly review as a guided wizard: clear (Inbox to zero), update (actions, calendar, waiting with overdue follow-ups, projects without a next action), create (Someday). §5.15 puts the weekly goal reflection inside it. Rules shared with the brief: code computes facts, dates and schedules; the model only phrases in the tone; nothing changes without the user's confirmation. The data and services exist: task lists and ranking (`lists.rs`, `tasks.rs`), the calendar cache (`calendar.rs`), goal progress (`goals.rs`), the scheduler and brief phrasing (`scheduler.rs`, `brief.rs`), the Telegram channel. The desktop UI lives on another branch.

## Goals / Non-Goals

Goals: one review session the user can walk through in the app or the CLI, with every fact and every proposed change computed by code and tested with a fixed clock; a weekly job that prepares it; a short Telegram prompt.

Non-goals: a desktop screen in this change (APIs and events only), a conversation in Telegram, new task operations (the review uses the existing ones).

## Decisions

1. **Snapshot sessions.** A review is computed once at start and stored as JSON (`reviews.body`), like briefs. Proposals point at entries by id; accepting applies the change to the live item, so a later edit elsewhere does not corrupt the stored review (a stale proposal fails with the service's error and is recorded as `failed`). A fresh look is `lh review --fresh`.

2. **Steps and windows.** `actions`: open next actions with a due day ≤ today + 7 (overdue first, then by date). `waiting`: all waiting items (a weekly review looks at all of them), due follow-ups first. `projects`: active projects where `lists::is_stalled`. `someday`: items, then projects. `calendar`: tomorrow + 7 days from the cache (`brief::range_calendar`, the same stale/not-connected handling as the brief). `goals`: active goals from `Goals::list`, only while the part is on (no step otherwise). Each step has at most 30 entries.

3. **Proposal kinds** are the four from the brief: `complete`, `defer`, `drop`, `next_action`. Mapping: item complete → `Tasks::complete`; item defer → new due/follow-up date (`TaskPatch.due`; the proposed date is today + 7, or follow-up + 7 when the follow-up is still ahead; `date` on accept may be any ISO date or phrase, resolved by the task service with lh-time); item drop → move to `trashed`; someday item `next_action` → move to `next`; project `next_action` → new action in the project (and the project becomes active); project defer → `someday`; project drop → `dropped`; goal `next_action` → new action (in the goal's first project when there is one) set as the goal's `next_action_id`. Accept closes the other pending proposals of the same entry as `skipped`; they are not counted as user skips.

4. **Phrasing.** `brief::phrase_with(time, system, facts)` is extracted from the brief: same model choice (`brief_model`, else `default_model`), reasoning off, 60 s timeout, and the same number check. The review's system prompt keeps every count and question. Questions in steps stay code templates so the UI can show them next to the entries.

5. **Continue or start.** One open review at a time. `POST /v1/reviews` returns the open one (200) when it is younger than 3 days, else marks it `abandoned` and creates a new one (201); `fresh: true` always creates. The scheduled run follows the same rule, so a review started by hand on Saturday is continued on Sunday.

6. **Weekly schedule.** `scheduler::Plan { Daily(t), Weekly(weekday, t) }` with `next_after`/`latest_at_or_before` walking local dates (DST-safe through `scheduler::at`). The job key is `weekly sun 18:00 Europe/Moscow`; a settings change re-plans. The missed-run rule is unchanged: run late the same local day before the quiet hours, else skip (the review stays available on demand). The job is of kind `Brief`: it runs on quiet days, because the user picked the day; a time inside the quiet hours moves to their end like the brief time.

7. **Delivery.** App: the stored review plus SSE `review_ready {id, trigger}` on `/v1/reviews/events`. Telegram (only for scheduled runs, only when `nudges.channels` has `telegram`): `BriefChannel::send_text` with «Пора еженедельного обзора.», a count line and the hint; results are kept in `deliveries`.

8. **Gate.** Starting and changing reviews needs the module and the part (409 `module_disabled`); reading stored reviews works with them off.

## Risks / Trade-offs

- A snapshot can go stale during a long review; acceptable for a weekly ritual, and `--fresh` rebuilds.
- Applying through the task service means the module gate applies twice (review and tasks); both say the same.
- The weekly missed-run rule skips a Sunday review missed by a sleeping Mac; the user still gets it on demand and next week. A longer catch-up window can come later if it proves annoying.
