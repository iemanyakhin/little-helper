## Why

Phase 5 (productivity core) starts with the weekly review, the fourth step of the practice (concept §5.13 "Обзор", scenario 10): once a week the user goes through the Inbox, the actions, the waiting items, the projects without a next action, Someday and the coming week's calendar, and the goals while that part is on. The module registry already declares the part `weekly_review` and the job `weekly_review`, the scheduler from `add-daily-brief` runs daily jobs only, and the lists (`add-tasks-lists`), the calendar cache (`add-calendar-read`) and goal progress (`add-goals`) already compute every fact the review needs. Nothing yet puts them together, lets the user decide item by item, or reminds the user that it is time.

## What Changes

- **Review steps computed by code** (`lhd::review::build`, pure, fixed-clock tests): `inbox` (items and the oldest one's age), `actions` (next actions overdue or due within 7 days), `waiting` (every waiting item, due follow-ups first), `projects` (active projects without a next action), `someday` (items and projects), `calendar` (events from tomorrow for 7 days, from the calendar cache), `goals` (part `goals` on: progress against plan, stalled, reflection due, no next action). Neutral names throughout.
- **Proposals, applied only on accept**: each entry carries proposals of kind `complete`, `defer` (a date computed by code, a week ahead by default, editable), `drop` or `next_action` (needs a title). Accept applies it through the existing task and goal services and closes the entry's alternatives; skip records the choice; a step can be marked gone through; finishing skips what is left. Every proposal keeps its status and result; the review keeps counts (`outcome`).
- **Model only phrases**: code writes the summary and the step questions in the UI language; the brief model rewrites them in `nudges.tone` under the brief's rules (no new numbers, no shame or pressure); any failure keeps the plain text with the reason.
- **Sessions**: stored in `lh.db` (migration `0012_reviews.sql`), status `open|done|abandoned`, trigger `manual|scheduled`. Starting while a review younger than 3 days is open continues it; `fresh` (or an older one) abandons it.
- **Schedule**: job `weekly_review` (part `weekly_review`) weekly at `modules.productivity.review_day` (default `sun`) and `review_time` (default `18:00`), a time inside the quiet hours moves to their end. The scheduler gains weekly plans (same persistence, DST and missed-run rules as the brief). A run prepares the review, announces it over SSE `review_ready` and, when `nudges.channels` has `telegram`, sends a short «Пора еженедельного обзора» with counts and a hint to open the app or run `lh review` (no interaction in Telegram).
- **API**: `POST /v1/reviews`, `GET /v1/reviews`, `GET /v1/reviews/current`, `GET /v1/reviews/{id}`, `GET /v1/reviews/events`, `POST /v1/reviews/{id}/proposals/{pid}/accept|skip`, `POST /v1/reviews/{id}/steps/{step}/done`, `POST /v1/reviews/{id}/complete`.
- **CLI**: `lh review [--fresh] [--json]`, `lh review accept <n> [--title] [--date]`, `lh review skip <n>`, `lh review step <step>`, `lh review finish`, `lh review list`.

Out of scope: the Review screen in the desktop app (UI branch; tasks listed here), interaction in Telegram, mail and note tails in the Inbox step, the calendar of the past week and the 2–3 weeks ahead from the concept (one week ahead now), system health metrics, a review model of its own.

## Capabilities

### New Capabilities
- `weekly-review`: steps, proposals, phrasing, sessions, schedule, Telegram prompt, API.
- `cli-review`: `lh review`.

### Modified Capabilities
None (`daily-brief`, `module-registry` and `settings` are still open changes; the weekly plan of the scheduler and the two new keys are described here).

## Impact

`lhd`: new `review.rs`, `review_api.rs`, `store/review.rs`, migration 12; `scheduler.rs` gains `Plan` (daily/weekly) and runs `weekly_review`; `brief.rs` shares `range_calendar`, `phrase_with`, `day_text`, `hhmm` and `BriefChannel::send_text`; `telegram.rs` implements `send_text`; `settings.rs` gains `review_day`, `review_time`; `lib.rs` wiring. `lh-proto`: `review` module. `lh-core`: catalog keys `review.*`, `cli.review.*`. `lh-cli`: `review.rs`. No new dependencies.
