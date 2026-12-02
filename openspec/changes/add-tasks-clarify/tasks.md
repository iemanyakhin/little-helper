# Tasks

## 1. Storage and wire types

- [x] 1.1 Migration `0005_tasks_clarify.sql` (`task_items`, `task_projects`, `clarify_suggestions`, `clarify_examples`); `Db` queries in `store/tasks.rs`; `lh-proto` `tasks.rs` types
- [x] 1.2 Setting `modules.productivity.clarify_model`

## 2. Clarify pipeline

- [x] 2.1 `lhd::clarify`: prompt (now line, contexts, projects, examples, delimited item text), strict schema, validation, two-minute flag
- [x] 2.2 Due resolution: phrase must occur in the text, `TimeCtx::resolve_text_at` (rules, then the fallback) anchored at the capture time; ambiguity with candidates, question and rule options
- [x] 2.3 Accept (kinds → task items/projects, edits, done, remember rule, correction examples, one transaction, event), reject, batches, module and model gates
- [x] 2.4 Unit tests (`clarify.rs`, `store/tasks.rs`): `schema_is_strict_and_has_no_date_field`, `answers_are_validated`, `titles_fall_back_to_the_text`, `contexts_and_phrases`, `edited_due_dates`, `prompt_marks_the_item_as_data`, `accept_is_one_transaction_and_examples_are_capped`, `suggestion_removed_with_the_inbox_item`

## 3. API

- [x] 3.1 Routes `POST /v1/inbox/{id}/clarify|accept|reject`, `POST /v1/inbox/clarify`, `POST /v1/inbox/accept`, `GET /v1/inbox/suggestions`, `GET /v1/tasks`, `GET /v1/projects`; `lh-client` calls
- [x] 3.2 HTTP tests with the fake model (`crates/lhd/tests/clarify.rs`): `action_with_context_and_due_date`, `invalid_model_answer`, `due_anchored_at_the_capture_time`, `invented_phrase_dropped`, `uncovered_phrase_goes_through_the_temporal_fallback`, `choose_and_remember`, `done_at_once`, `accept_an_action`, `project_reused_by_outcome`, `waiting_someday_reference_and_trash`, `stale_suggestion_refused`, `edited_before_accept`, `reject_keeps_the_item`, `clarify_the_whole_inbox` (also "Accept a batch"), `module_off`, `no_model`, `items_survive_a_restart`

## 4. Agent tools

- [x] 4.1 `inbox_list`, `inbox_clarify`, `inbox_process` scoped to `productivity`
- [x] 4.2 Tests: `tools_hidden_while_off`, `process_an_item_through_the_agent`

## 5. CLI

- [x] 5.1 `lh inbox clarify [ID]... [--json]` (interactive loop), `lh inbox accept`, `lh inbox reject`
- [x] 5.2 Tests (`crates/lh-cli/tests/clarify.rs`, scripted model): `accept_interactively`, `edit_interactively`, `reject_and_skip`, `json_cards`, `accept_with_an_edit_from_the_command_line`, `module_off`

## 6. Not in this change

- [x] 6.1 Inbox screen with cards in the desktop app (track A design system)
- [ ] 6.2 Lists, "what now" filters, project review (B5); reference items into memory/documents; the agent doing two-minute actions itself; an eval set for clarify quality

## 7. Verification

- [x] 7.1 fmt, clippy, tests, `openspec validate --all --strict`
- [x] 7.2 Live check with the user (morning; needs the real daemon and a real model; uses the Keychain, so only the user runs it). Steps:
  1. `scripts/build-dev.sh`, then `lh service restart` (migration 5 runs on start; check `lh doctor` is green).
  2. `lh module enable productivity`. Capture a few items of different kinds: `lh capture "позвонить Олегу насчёт договора до пятницы"`, `lh capture "ремонт на кухне"`, `lh capture "Олег пришлёт счёт в понедельник"`, `lh capture "выучить испанский когда-нибудь"`, `lh capture "код домофона 4512"`, `lh capture "ответить Ане да"`.
  3. `lh inbox clarify --json` → one card per item, no errors; check kinds (action / project / waiting / someday / reference / action with two-minute), next actions start with a verb, due dates match the phrases (e.g. «до пятницы» → this Friday) and nothing was accepted (`lh inbox list` still shows all).
  4. `lh inbox clarify` → go through the cards: `a` on the first, `d` on «ответить Ане да», `e` on one (change the context, due «в понедельник»), `r` on one, `s` on one. Summary line matches.
  5. `curl -s -H "Authorization: Bearer $(cat ~/Library/Application\ Support/Little\ Helper/api-token)" 'http://127.0.0.1:38470/v1/tasks?status=all'` and `/v1/projects` → the accepted items with contexts, due dates, the project of «ремонт на кухне».
  6. Capture `lh capture "позвонить маме в следующий четверг"` on a Monday (or another ambiguous phrase): the card shows the question; `lh inbox accept <id>` fails with the candidates; `lh inbox accept <id> --due <second candidate> --remember-rule` succeeds; a new capture of the same phrase is clarified with one date.
  7. `lh chat "разбери мои входящие"` → the model uses `inbox_list` / `inbox_clarify`, then `inbox_process`; the approval shows the outcome; approve with `lh approve <thread> <call> allow`.
  8. `lh module disable productivity`; `lh inbox clarify` exits 1 with the enable hint; `lh chat "разбери входящие"` has no inbox tools. Re-enable if wanted.
  9. Note the time per card (model latency) and any odd suggestions for prompt tuning; delete test items with `lh inbox rm <id>`.

  Result 2026-12-02 (chatgpt/gpt-6-luna): steps 1–5, 7–9 pass; 6 partly. 3: 6 cards in 12.7 s (~2 s each), all kinds right: action+@телефон+«до пятницы»→пт 4 дек; project «Отремонтировать кухню» with a verb-first next action; waiting on Олег, пн 7 дек; someday; reference; «ответить Ане да» two-minute. 4–5 (via `lh inbox accept/reject`): accept, `--done`, edit (context, due «в понедельник»), reject keeps the item; `/v1/tasks` and `/v1/projects` match. 6: «в следующую пятницу» resolved by the existing time rule (next-weekday=next-week) without a question; «в 7» showed candidates 19:00 / 07:00, accept without `due` failed with them, but `--remember-rule` failed with "this ambiguity has no rule to remember" instead of accepting for this item only. 7: «разбери мои входящие» → `inbox_list`, `inbox_process` (approved), `inbox_clarify` ×4, then one list for confirmation with a time question for «в 7». 8: module off → `lh inbox clarify` exit 1 with the hint; the chat had no inbox tools (it searched files for «Входящие» instead of suggesting the module). Test items deleted. Findings: question text English ("Morning or evening?"); `--remember-rule` on a rule-less ambiguity; with the module off the assistant doesn't know it exists.

## 8. Live-check fixes (2026-12-02)

- [x] 8.1 `remember_rule` on an ambiguity without a rule (a bare hour «в 7») accepts the item with the chosen candidate and returns `warnings: ["no rule was saved: …"]` in `ClarifyOutcome` instead of 400; `lh inbox accept` (and the interactive `lh inbox clarify`) print it to stderr; scenarios "Remember on an ambiguity without a rule" (`crates/lhd/tests/clarify.rs`, `crates/lh-cli/tests/clarify.rs`). A failure to store the rule in memory is a warning too.
- [x] 8.2 With the productivity module off the system prompt names it and how to enable it (Settings → Modules or «включи модуль продуктивности», applied with `settings_change`), so «разбери входящие» gets a suggestion instead of a file search; no tools added. Requirement "Off modules named in the prompt" in `add-module-registry-and-settings` (module-registry delta); test `off_module_named_in_the_prompt` (`crates/lhd/tests/settings.rs`)

6.1 was built in `add-ui-modes` (Inbox screen); its live check is open there. The lists/«what now» part of 6.2 was done in `add-tasks-lists`. 7.2 step 6: `--remember-rule` on a rule-less ambiguity fixed in 5907198.

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 6.2 rest — reference items into memory/documents, the agent doing two-minute actions itself, an eval set for clarify quality; the test item `01a23579…` left in the user's Inbox (accept or remove).
