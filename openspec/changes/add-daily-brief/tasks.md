# Tasks

## 1. Storage, settings and wire types

- [x] 1.1 Migration `0008_brief.sql` (`scheduler_jobs`, `briefs`); `store/brief.rs` job and brief reads and writes
- [x] 1.2 Settings `modules.productivity.brief_time` (validated `HH:MM`) and `brief_model`
- [x] 1.3 `lh-proto::brief`: `BriefData`, `BriefCalendar`, `Brief`, `BriefDelivery`, `BriefList`, `NewBrief`, `BriefReady`, `JobInfo`, `JobList`, `brief_ready`

## 2. Scheduler

- [x] 2.1 `lhd::scheduler`: quiet interval, brief time, instants in the user's zone (DST), next/latest occurrence, missed-run decision, quiet days, reminder admission
- [x] 2.2 Unit tests: `quiet_interval_crosses_midnight`, `brief_time_defaults_to_end_of_quiet_hours`, `next_run_in_the_users_zone`, `dst_gap_runs_after_the_gap`, `dst_fold_runs_once`, `missed_run_policy`, `reminders_respect_quiet_days_hours_and_limit`
- [x] 2.3 `Scheduler::tick` (plan, re-plan, run, skip, record), `jobs()`, background loop behind `Options::with_scheduler` (set in `lhd` main)

## 3. Brief

- [x] 3.1 `lhd::brief`: facts (`build`), plain text (`render`), tone fragments and prompt, number post-check, phrasing with fallback, storage, SSE, `BriefChannel` + `TelegramStub`
- [x] 3.2 Unit tests: `sections_are_computed_by_code`, `suggestions_capped_at_five`, `check_rejects_invented_numbers`, `every_tone_has_a_style_and_forbids_pressure`
- [x] 3.3 Routes in `brief_api.rs`; `lh-client` calls
- [x] 3.4 HTTP tests (`crates/lhd/tests/brief.rs`, fixed clock, scripted model and calendar): `brief_from_the_days_facts_phrased_by_the_model`, `plain_text_without_a_model`, `invented_numbers_fall_back_to_the_plain_text`, `model_failure_gives_the_plain_text`, `module_off_refuses_new_briefs_and_keeps_old_ones`, `brief_for_another_date`, `telegram_channel`, `scheduled_brief_runs_at_the_brief_time`, `missed_runs_after_sleep`, `jobs_survive_a_restart`, `module_off_skips_the_job`, `brief_time_change_and_quiet_day`

## 4. CLI

- [x] 4.1 `lh brief [--now] [--date] [--json]`
- [x] 4.2 Tests (`crates/lh-cli/tests/brief.rs`): `build_now`, `no_brief_yet`, `another_date_as_json`, `module_off`

## 5. Checks

- [x] 5.1 `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `openspec validate --all --strict`
- [x] 5.2 Live check (with the user, real data dir, `scripts/build-dev.sh`; Keychain must already allow the dev identity):
  1. `lh module enable productivity`; have a few actions with due dates, a waiting item and a calendar account (B6).
  2. `lh brief --now` → the brief phrased by the default model; facts match `lh actions --now`, `lh waiting`, `lh calendar events`.
  3. `lh settings set nudges.tone coach` (or edit `settings.yaml`), `lh brief --now` → questions instead of advice, no changed times.
  4. Stop the network, `lh brief --now` → the plain text and "(plain text: …)".
  5. `curl -s -H "Authorization: Bearer $(cat ~/Library/Application\ Support/Little\ Helper/api-token)" http://127.0.0.1:38470/v1/scheduler/jobs` → `morning_brief` with the next run at the end of the quiet hours.
  6. Leave the Mac asleep over 09:00, wake it before 21:00 → one brief within a minute (`lh brief` shows it, trigger `scheduled`).

  Result 2026-12-02 (chatgpt/gpt-6-luna): steps 1–5 pass (no calendar account yet, the brief says so). 2: `lh brief --now` in ~3 s; facts match `lh actions`/`lh waiting` (due today, overdue follow-up, two suggestions, both stalled projects). 3: tone `coach` turned every block into a question, same facts and dates. 4: simulated offline with `brief_model: ollama/qwen3:8b` while Ollama was stopped → the plain text with "(plain text: … Connection refused)". Found and fixed: `modules.productivity.brief_model` / `brief_time` / `clarify_model` were rejected as unknown keys by PATCH and `lh settings set` (optional fields were skipped when building the schema) — commit "settings: optional module keys…". 5: `/v1/scheduler/jobs` → `morning_brief` daily 09:00 Europe/Moscow. 6 (variant without sleep): the scheduled run fired at 09:00:07 MSK on 2026-12-02 (`last_status: ran`, brief trigger `scheduled`, phrased by the model, calendar included), next run 2026-12-03 09:00. The sleep-over-09:00 case remains covered by unit tests only.

## 6. Live fix 2026-12-02: the scheduled brief said «событий нет»

- [x] 6.1 Root cause: the 09:00 brief found the cache older than 15 minutes and re-read the day from EventKit; the fresh `EKEventStore` saw no calendars (unified log: only the access check reached `calaccessd`, no data connection, unlike the good reads at 08:41 and 09:22) and EventKit answers that with empty arrays, not an error. `lh-platform` returned `Ok([])` for "none of the wanted calendars visible", the daemon cached it as a fresh empty day (deleting the cached events) and the brief said there were no events. Not the cache key, zone or range: the windows and `day_start` were the same as at 08:41. Why the store was blind at that moment is EventKit-internal (unverified); it did not happen in a manual retry after 16 idle minutes.
- [x] 6.2 Fix: `lh_platform::calendar::pick_calendars`: asking for calendars and seeing none of them is an error (`unavailable`), so a blind store keeps the cached events, marks them `stale` and records an issue (calendar-read "Store that sees no calendars"; `FakeEventStore::set_blind`). The plain text says the calendar could not be read instead of «Событий нет» when nothing is cached (daily-brief "Unreadable calendar is not an empty day"). Tests: `store_that_sees_no_calendars`, `unreadable_calendar_is_not_an_empty_day` (fails without the fix), `none_of_the_wanted_calendars_visible_is_an_error`.
- [x] 6.3 Telegram `/brief` now always builds a new brief (trigger `telegram`) instead of resending the stored one: simplest rule that is always current (calendar and lists change during the day); costs one model call per command (telegram-bot "Brief command builds a new brief").

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 5.2 step 6 with the Mac asleep over 09:00 (covered by unit tests only).
