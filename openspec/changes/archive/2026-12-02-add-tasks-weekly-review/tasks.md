## 1. Schedule and settings

- [x] 1.1 `modules.productivity.review_day` (default `sun`) and `review_time` (default `18:00`, validated `HH:MM`); test `settings::tests::review_day_and_time`
- [x] 1.2 `scheduler::Plan` (daily, weekly) with DST-safe `next_after` / `latest_at_or_before`, key `weekly sun 18:00 <zone>`; `review_plan` moves a time inside the quiet hours to their end; job `weekly_review` in `JOBS`; unit tests `weekly_review_plan`, `weekly_missed_run_policy_and_dst`

## 2. Review service

- [x] 2.1 `lh-proto::review` wire types; migration `0012_reviews.sql`, `store/review.rs`
- [x] 2.2 `review::build` (pure steps and proposals), `counts`, `render_intro`, `telegram_text`; catalog keys `review.*`; unit tests `steps_are_computed_by_code`, `inbox_note_and_calendar_and_goals`, `english_texts`, `outcome_counts`
- [x] 2.3 `brief::phrase_with`, `brief::range_calendar`, `BriefChannel::send_text` (Telegram implementation) shared with the brief
- [x] 2.4 `Reviews`: start/continue/abandon, accept (task and goal services), skip, step done, complete, outcome; scheduled run with SSE `review_ready` and the Telegram prompt
- [x] 2.5 API `review_api.rs`; HTTP tests (`crates/lhd/tests/review.rs`): `review_steps_computed_by_code`, `summary_phrased_by_the_model`, `accepted_proposals_are_applied_and_recorded`, `drop_and_skip`, `open_review_is_continued_and_fresh_abandons`, `module_or_part_off_refuses_new_reviews`, `goals_step_with_progress_and_next_action`, `scheduled_review_on_sunday_with_a_telegram_prompt`, `missed_or_disabled_scheduled_review`

## 3. CLI

- [x] 3.1 `lh review [--fresh] [--json]`, `accept`, `skip`, `step`, `finish`, `list`
- [x] 3.2 Tests (`crates/lh-cli/tests/review.rs`): `start_and_print`, `accept_skip_step_and_finish`, `next_action_needs_a_title`, `module_off`

## 4. Desktop (`apps/desktop`; spec delta `desktop-review`)

- [x] 4.1 «Обзор» screen: intro, steps as a wizard (one step at a time, progress), entries with proposal buttons (`next_action` asks for a title, `defer` shows the date with a date picker), «Шаг пройден», «Завершить»; uses `/v1/reviews*` (`src/pages/review-page.tsx`, commands `review_*` in `src-tauri/src/productivity_cmd.rs`). Tests: Vitest `review_steps_wizard`, Playwright `e2e/review.spec.ts` «weekly review» (both themes, axe), Rust `review_reminder_and_settings_commands`
- [x] 4.2 Subscribe to `/v1/reviews/events`; on `review_ready` show a notification «Пора еженедельного обзора» that opens the screen (Rust watcher with reconnect → system notification + event `review-ready` → toast with «Открыть»; a click on the macOS notification itself only brings the app forward: the desktop notification plugin has no click actions). Tests: Rust unit `late_reminder_names_the_time` (event parsing), Vitest `review_ready_toast opens the review screen`
- [x] 4.3 Settings → Модули → «Еженедельный обзор»: day and time (`modules.productivity.review_day`, `review_time`), plus the brief time; written by the limited `set_setting` command. Tests: Vitest `review_schedule_settings`, Rust `review_reminder_and_settings_commands` (key list enforced)

## 5. Checks

- [x] 5.1 `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `openspec validate --all --strict`
- [ ] 5.2 Live check (with the user, after `scripts/build-dev.sh` and `lh service update`):
  1. `lh module enable productivity`; have an overdue action, a waiting item, a project without a next action and a Someday item.
  2. `lh review` → steps with real items; the intro phrased by the default model in `nudges.tone` (or the plain text with the reason).
  3. `lh review accept <n>` on a «Сделано» → `lh actions` no longer shows it; `lh review accept <n> --title "…"` on a project → `lh projects` shows the action.
  4. `lh review finish` → «Обзор завершён: принято N…»; `lh review list` shows it `done`.
  5. `lh settings set modules.productivity.review_time "<now + 3 min>"` with today's weekday in `review_day`, Telegram paired and `telegram` in `nudges.channels` → within ~3 minutes Telegram gets «Пора еженедельного обзора.» and `curl …/v1/scheduler/jobs` shows `weekly_review` `ran` and the next run a week later.

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 5.2 all steps (review on real data, accepting proposals, finish, scheduled run with Telegram); the Review screen, notification and day/time settings in the app.
