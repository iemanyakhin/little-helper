# Tasks

## 1. Storage and wire types

- [x] 1.1 Migration `0011_goals.sql` (goals, key results, check-ins, analyses, reflections); `store/goals.rs` reads and one-transaction writes
- [x] 1.2 `lh-proto::goals`: entities, progress views, requests, `goals_changed`, `BriefGoal`; `BriefData.goals`
- [x] 1.3 Test: `goal_round_trip_and_cascade` (store)

## 2. Pure parts (`lhd::goals`)

- [x] 2.1 Frameworks (neutral names, cadence, questions; method texts vendored from goal-frameworks-coach with notices in `crates/lhd/frameworks/`)
- [x] 2.2 Progress math, trend, stalled, needs-next-action, schedule; RRULE subset; month/season deadlines («к маю», «в мае», «к лету») computed by code; proposal validation; brief line
- [x] 2.3 Unit tests: `linear_and_clamped_key_result_progress`, `behind_schedule_against_elapsed_time`, `goal_percent_from_milestones_or_actions`, `trend_of_the_last_checkins`, `stalled_after_days_without_movement`, `weekly_reflection_on_the_frameworks_day`, `questions_follow_framework_and_format`, `percentages_and_absolute_dates_detected`, `proposal_validated_by_code`, `month_and_season_deadlines`, `brief_line_names_the_reasons`, `schema_is_strict`, `answers_with_fences_parse`

## 3. Service, API, tools, brief

- [x] 3.1 `Goals` service (gate on module + part, CRUD, key results, check-ins, analyze/accept/reject, reflections with checked summary, brief goals); `goals_api.rs`; SSE `goals_changed`; `lh-client` calls
- [x] 3.2 Tools `goals_list`, `goal_checkin` (approval with computed progress), `goal_analyze`, `goal_reflect`, scoped to `(productivity, goals)`
- [x] 3.3 Brief: goals behind, stalled or due for a reflection, one «Цели:» line while the part is on
- [x] 3.4 HTTP tests (`crates/lhd/tests/goals.rs`, fixed clock, scripted model): `goal_with_a_phrase_target_date`, `invalid_goal_refused`, `behind_schedule_against_elapsed_time`, `stalled_after_days_without_movement`, `proposal_validated_and_accepted`, `reflection_with_a_summary`, `summary_with_an_invented_number`, `part_off_refuses_writes`, `events_for_writes`, `tools_hidden_while_the_part_is_off`, `checkin_through_the_agent`, `brief_names_a_goal_behind_schedule`

## 4. CLI

- [x] 4.1 `lh goals list|show|add|checkin|analyze|accept|reject|reflect|delete`
- [x] 4.2 Tests (`crates/lh-cli/tests/goals.rs`): `add_check_in_and_list`, `analyze_from_the_command_line`, `part_off`

## 5. Desktop (UI branch `ui/design-system-react`)

- [x] 5.1 «Цели» in the sidebar only while module and part are on; goals list (goals.html); goal page (goal.html): KRs, check-in form, next action, analysis card with accept/reject, reflections and «Провести рефлексию»
- [x] 5.2 Tests: `goals-page.test.tsx` (`sidebar follows the module part`, `goal cards with progress`, `new goal from the list`, `check-in from the goal page`, `accept an analysis`, `reflection with the framework questions`), `e2e/goals.spec.ts` (both themes + axe), compare pairs `goals` and `goal`, Rust `goal_commands` (src-tauri/tests/commands.rs)

## 6. Checks

- [x] 6.1 `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `openspec validate --all --strict`
- [ ] 6.2 Live check with chatgpt/gpt-6-luna (one analyze call). Not run on 2026-12-02: a model call makes lhd read the ChatGPT token from the Keychain, which currently waits for a macOS approval (see add-composer-context 6.1); agents must not trigger it. Steps once the user has answered «Always Allow»:
  1. `lh goals add "Пробежать полумарафон к маю" --framework smart --target "к маю"` → target 2027-05-01, next reflection on Friday.
  2. `lh goals analyze <id>` → proposal: refined wording, key results, if-then plan, first next action with a due date resolved by code (warnings name anything dropped).
  3. `lh goals accept <id>` → key results and the next action (`lh actions`); `lh goals show <id>`.
  4. `lh goals delete <id>` (and `lh done`/delete the created task) unless the user keeps the goal.

Note: the code of this change landed in 502f31a (committed together with add-generation-limits by another agent from a shared index); later commits carry the follow-ups.

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 6.2 goal analysis on chatgpt/gpt-6-luna (add → analyze → accept → show, then clean up); the Goals screen in the app.
