# Tasks

## 1. Storage and wire types

- [x] 1.1 Migration `0006_tasks_lists.sql` (`task_items.defer_until`, `task_projects.completed_at`); `store/tasks.rs` item/project reads and writes (one transaction per operation)
- [x] 1.2 `lh-proto`: `TaskItem.defer_until`, `Project.completed_at`, requests (new item, patch, move, defer, new project, project patch, project complete), views (next groups, project rows, waiting rows, someday, now answer), `tasks_changed`
- [x] 1.3 Test: `items_from_an_earlier_version` (schema 5 → 6)

## 2. Lists and ranking (pure)

- [x] 2.1 `lhd::lists`: date classes against a fixed now and zone, minutes parser, filters, ranking order and reasons, grouping, stalled flags, waiting order
- [x] 2.2 Unit tests (`lists.rs`): `date_classes`, `minutes`, `ranking_order_and_reasons`, `filters_keep_items_without_values`, `groups_and_stalled`

## 3. Service and API

- [x] 3.1 `lhd::tasks`: validation, dates through `edit_due`, module gate, events; clarify accept publishes `tasks_changed`
- [x] 3.2 Routes in `tasks_api.rs` (`/v1/tasks…`, `/v1/projects…`, `/v1/lists/*`, `/v1/now`, `/v1/tasks/events`); `lh-client` calls
- [x] 3.3 HTTP tests (`crates/lhd/tests/lists.rs`, fixed clock): `add_an_action_with_a_phrase_due_date`, `edit_and_delete`, `invalid_input_refused`, `complete_the_last_action_of_a_project`, `complete_twice`, `deferred_until_tomorrow`, `move_through_the_lists`, `waiting_needs_a_person`, `project_with_its_first_action`, `duplicate_outcome`, `complete_with_open_items`, `delete_keeps_the_items`, `grouped_by_context`, `stalled_project_flagged`, `waiting_sorted_and_overdue`, `someday_items_and_projects`, `filter_by_context_time_and_energy`, `due_dates_first_then_age`, `unreadable_filter`, `module_off`, `events_for_writes`, `event_from_clarify_accept`

## 4. Agent tools

- [x] 4.1 `tasks_now`, `tasks_list`, `task_add`, `task_update` scoped to `productivity`
- [x] 4.2 Tests: `tools_hidden_while_off`, `what_now_through_the_agent`, `complete_through_the_agent`, `add_through_the_agent_shows_the_date`

## 5. CLI

- [x] 5.1 `lh actions`, `lh projects`, `lh waiting`, `lh someday`, `lh done`
- [x] 5.2 Tests (`crates/lh-cli/tests/tasks.rs`): `grouped_list`, `what_now_from_the_command_line`, `json`, `stalled_project_marked`, `waiting_and_someday`, `done`, `module_off`

## 6. Checks

- [x] 6.1 `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `openspec validate --all --strict`
- [ ] 6.2 Live check (with the user, real data dir, `scripts/build-dev.sh`; Keychain must already allow the dev identity):
  1. `lh module enable productivity`; clarify a few Inbox items (`lh inbox clarify`) or have B4 items already.
  2. `lh actions` → groups by context; `lh actions --context @телефон --time 15m --energy low` → the ranked list with reasons fits what you would pick.
  3. `lh projects` → projects with counts; a project without a next action is marked.
  4. `lh done <id>` on a project's last action → the hint about the project; `lh projects` marks it.
  5. `lh waiting`, `lh someday` → the items from clarify; overdue follow-ups marked.
  6. `curl -s -H "Authorization: Bearer $(cat ~/Library/Application\ Support/Little\ Helper/api-token)" 'http://127.0.0.1:38470/v1/now?energy=low'` → JSON with reasons and `stalled_projects`.
  7. `lh chat "что мне сделать сейчас, у меня 15 минут и я на телефоне"` → the model calls `tasks_now`; `lh chat "отметь звонок Олегу выполненным"` → `task_update` approval names the item.
  8. `lh module disable productivity`; `lh done <id>` exits 1 with the hint; `lh actions` still lists.

  Result 2026-12-02 (chatgpt/gpt-6-luna, test data created over the API and deleted afterwards): steps 1–8 pass. 2: groups by context; `--context @телефон --time 15m --energy low` ranked the overdue call first, then «Написать маме», with reasons; the stalled project was flagged. 3–4: `lh done` on the project's last action printed the hint and `lh projects` marked both projects. 5: overdue follow-up marked in `lh waiting`; `lh someday` lists. 6: `/v1/now?energy=low` returns reasons and `stalled_projects`. 7: the model called `tasks_now` with context and time and answered with the overdue call first; «отметь звонок Олегу выполненным» → `tasks_list` then `task_update` with an approval naming the item. 8: module off → `lh done` exit 1 with the hint, `lh actions` still lists.

## 7. Not in this change

- Available time from the calendar (B6/B7), importance, areas, recurring actions, follow-up drafts, weekly review, desktop screens, Markdown export, the `lh-tasks` crate.
