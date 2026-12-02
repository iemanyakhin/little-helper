## 1. Model and storage

- [x] 1.1 `lh-proto::reminders` (Reminder, NewReminder, ReminderList, BriefReminder, GoalNudges); `BriefData.reminders`
- [x] 1.2 Migration `0013_reminders.sql` (`reminders` with a unique dedupe key, `goal_nudges`); `store/reminders.rs`

## 2. Policy and planning (pure, fixed clock)

- [x] 2.1 `reminders::decide`: quiet hours hold (DST-safe end), explicit exceptions, quiet days, daily limit, brief-only channel; unit tests `nudge_on_a_weekday_afternoon_is_delivered`, `quiet_hours_hold_until_their_end`, `quiet_hours_end_across_a_dst_change`, `weekends_are_brief_only_for_nudges`, `daily_limit_folds_the_rest`, `brief_only_channel_folds`
- [x] 2.2 `split_phrase`, `derived` (timed actions with lead, timed follow-ups, window), `message` (late text); unit tests `phrase_split`, `derived_reminders_for_timed_items_only`, `late_message_names_the_time`

## 3. Service, job, API, tool

- [x] 3.1 `Reminders`: add (explicit, works with the module off), list, get, cancel, goal overrides, `plan_goal_nudges`, `tick` (plan items, relevance, policy, delivery to app/SSE/Telegram, no repeats), folded/briefed
- [x] 3.2 Scheduler: job `goal_nudges` (daily 12:00), reminder tick after jobs; brief section «Напоминания:» and marking `briefed`
- [x] 3.3 API `reminders_api.rs` (`/v1/reminders*`, `/v1/goals/{id}/nudges`); tool `reminder_add` (unscoped, approval with the computed moment)
- [x] 3.4 HTTP tests (`crates/lhd/tests/reminders.rs`): `explicit_reminder_by_a_phrase_with_the_module_off`, `explicit_reminder_errors_and_cancel`, `quiet_hours_and_missed_reminders`, `reminders_survive_a_restart`, `explicit_reminder_across_a_dst_change`, `action_reminders_at_the_time_and_before`, `changed_or_done_items_are_not_reminded`, `waiting_follow_up_reminder`, `daily_limit_folds_into_the_next_brief`, `weekends_are_brief_only_for_nudges`, `module_off_stops_nudges_but_not_explicit_reminders`, `goal_reminders_follow_the_frequency_and_overrides`, `goal_reminder_default_and_phrasing`, `reminder_tool_approval_and_call`; brief and review scheduler tests updated for the new job

## 4. CLI

- [x] 4.1 `lh remind <text…> [--at] [--json]`, `lh reminders [--all] [--json]`, `lh reminders cancel <id>`; `lh-client` generic `delete`
- [x] 4.2 Tests (`crates/lh-cli/tests/reminders.rs`): `remind_by_a_phrase`, `no_time_in_the_text`

## 5. Desktop (`apps/desktop`; spec delta `desktop-reminders`)

- [x] 5.1 Subscribe to `/v1/reminders/events`; show a system notification (Tauri notification plugin) and an in-app toast for each `reminder`; late ones say when they were due (`Core::watch_events`, `productivity_cmd::spawn_watchers`, `useDaemonEvents`). Tests: Rust `late_reminder_names_the_time`, `review_reminder_and_settings_commands` (stream subscribed), Vitest `reminder_event_toast`, Playwright «reminders». The real macOS notification is unverified (needs the running app)
- [x] 5.2 «Напоминания» list (Today screen and Settings → «Цели и напоминания»): upcoming (`scheduled`, `held`, `folded`) with cancel; delivered history; «Напомнить» on every next action row. Tests: Vitest `reminder_list_and_cancel`, Playwright «reminders»
- [x] 5.3 Goal page: «Напоминания по цели» — tone, frequency, channels («как в настройках / своё») via `/v1/goals/{id}/nudges`; plus the progress chart card (prototype goal.html). Tests: Vitest `goal_nudges`, `progress_chart_card`, Playwright «goal page»
- [x] 5.4 Settings → «Цели и напоминания»: the `nudges.*` fields (tone, stalled days and frequency, action reminders and lead, channels, quiet hours and days, daily limit); also «Общие» language, «Telegram», «Память и бэкап», «MCP». Tests: Vitest `nudge_settings`, «language, Telegram on request with pairing, backup and MCP», Playwright «settings sections»

## 6. Checks

- [x] 6.1 `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `openspec validate --all --strict`
- [ ] 6.2 Live check (with the user, after `scripts/build-dev.sh` and `lh service update`):
  1. Module off: `lh remind через 3 минуты проверить напоминание` (or `--at "<HH:MM in 3 min>"`) → «Напомню …»; within ~3.5 minutes `lh reminders --all` shows it `delivered`; with Telegram paired and `lh settings set nudges.channels '["app","telegram"]'`, Telegram gets «Напоминание: проверить напоминание».
  2. In `lh chat`: «напомни завтра в 10 позвонить Олегу» → the approval card shows «Когда: <завтра> 10:00 («завтра в 10»)»; approve; `lh reminders` lists it.
  3. Module on: create an action with a due time 3 minutes ahead (`curl -s -X POST -H "Authorization: Bearer $(cat ~/Library/Application\ Support/Little\ Helper/api-token)" -H 'Content-Type: application/json' -d '{"title":"Тест напоминания","due":"<today>T<HH:MM>"}' http://127.0.0.1:38470/v1/tasks`, or by chat «добавь задачу … сегодня в HH:MM») → «Пора: Тест напоминания» arrives once.
  4. Close the lid over a reminder's time (before 21:00), open it → the reminder arrives within a minute, marked late («было на …»).
  5. Set a reminder for 21:30 by `--at`, another for 20:50 and sleep the Mac until 21:10 → the 21:30 one comes at 21:30, the 20:50 one at 09:00 next morning.
  6. Goals part on, a goal without movement for 7+ days, `lh settings set nudges.stalled_frequency daily` → the next day at 12:00 one goal reminder in the set tone.

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 6.2 all steps (explicit reminder, from chat, due time of a task, sleep over the time, quiet hours, goal reminder); system notifications, reminder list and settings in the app.
