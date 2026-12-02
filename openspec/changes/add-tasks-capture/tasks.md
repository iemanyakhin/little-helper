# Tasks

## 1. Storage and suggestion

- [x] 1.1 Migration `0004_inbox.sql`; `Db` inbox queries (insert, get, list by status, update, delete); `lh-proto` inbox types
- [x] 1.2 `lhd::inbox::Inbox`: capture (validation, attachments with safe names and all-or-nothing write, suggestion by `lh-time` rules anchored at `created_at`, uncovered spans), update (re-suggest), delete (files), broadcast events
- [x] 1.3 Unit tests (`crates/lhd/src/inbox.rs`, `store/inbox.rs`): `weekday_deadline`, `time_of_day`, `no_time_phrase`, `uncovered_phrase`, `edit_keeps_the_capture_anchor`, `duration_is_not_a_date`, `ambiguous_keeps_candidates`, `safe_names`, `inbox_rows_round_trip`

## 2. API and events

- [x] 2.1 Routes `POST|GET /v1/inbox`, `GET|PATCH|DELETE /v1/inbox/{id}`, `GET /v1/inbox/events` (SSE `inbox_changed`), body limit; `lh-client` calls
- [x] 2.2 HTTP tests (`crates/lhd/tests/inbox.rs`): `item_survives_a_restart`, `capture_with_no_model_configured`, `capture_is_fast`, `create_list_update_delete`, `empty_capture_refused`, `forged_thread_channel_refused`, `file_attached`, `too_large_refused`, `delete_removes_files`, `event_after_a_capture`, `captured_while_off_listed_when_on`, `edit_keeps_the_capture_anchor`, `suggestions_use_the_settings_zone`

## 3. Agent tool

- [x] 3.1 `inbox_add` (risk `write`, approval text with the suggested date, source `thread`), registered with `Registry::with_in("productivity", None, …)`
- [x] 3.2 Tests (fake model): `tool_hidden_while_off`, `tool_adds_an_approved_item`

## 4. CLI

- [x] 4.1 `lh capture [TEXT]... [--file PATH]... [--json]` (stdin, module-off hint), `lh inbox list|show|rm`
- [x] 4.2 Tests (`crates/lh-cli/tests/capture.rs`): `capture_text`, `capture_from_stdin`, `capture_with_a_file`, `nothing_to_capture`, `module_off_hint`, `list_and_remove`

## 5. Not in this change (left open on purpose)

- [ ] 5.1 Global hotkey ⌥⇧Space in the desktop app: a small capture window (text → Enter → `POST /v1/inbox` with channel `hotkey`); with the module off it opens a quick question in chat (concept §5.13). Needs the new design system (track A, A2/A5); Linux Wayland falls back to a DE shortcut bound to `lh capture`.
- [x] 5.2 Telegram bot: long polling from `lhd`, token from `lh secret set telegram`, only the user's chat id, messages are untrusted data, channel `telegram` with the message id as reference, < 2 s to the Inbox. Needs the user's bot token from @BotFather.
- [x] 5.3 Clarification of items (B4, `add-tasks-clarify`): model fallback for `uncovered` phrases, ambiguity questions, status `processed` with a link to the produced item.

## 6. Verification

- [x] 6.1 fmt, clippy, tests, `openspec validate --all --strict`
- [x] 6.2 Live check with the user (morning; needs the real daemon). Steps:
  1. `scripts/build-dev.sh`, then `lh service restart` (the daemon must run the new code; the migration runs on start).
  2. Module off: `lh capture "купить подарок маме до пятницы"` → prints the id, `suggested: пт, 4 дек 2026 ("до пятницы")` (the date depends on the day) and the hint to enable the module. `lh inbox list` shows it.
  3. `time lh capture "идея: подкаст"` → well under a second end to end (the daemon part is < 100 ms; `lh` start-up adds the rest). Works with Wi-Fi off.
  4. `echo "мысль из пайпа" | lh capture` and `lh capture "скан" --file ~/Desktop/<some file>` → `lh inbox show <id>` lists the file; it is in `~/Library/Application Support/Little Helper/modules/productivity/inbox/<id>/`.
  5. In another terminal: `curl -N -H "Authorization: Bearer $(cat ~/Library/Application\ Support/Little\ Helper/api-token)" http://127.0.0.1:38470/v1/inbox/events`, then capture again → an `inbox_changed` `created` event appears.
  6. `lh module enable productivity`; `lh chat "добавь в задачи: позвонить Олегу насчёт договора после обеда"` → the model calls `inbox_add`; the approval shows the text and the suggested date; approve with `lh approve <thread> <call> allow`; `lh inbox list` shows it (channel `thread`).
  7. `lh module disable productivity`; `lh chat "добавь в задачи купить хлеб"` → the model has no `inbox_add` (answers without it); `lh inbox list` still shows the earlier items.
  8. `lh inbox rm <id>` for the test items; the attachment directory disappears.

  Result 2026-12-02 (MacBook Pro, signed dev build, chatgpt/gpt-6-luna): steps 1–8 pass. 2: «до пятницы» → пт, 4 дек 2026 with the module-off hint. 3: `lh capture` 0.01 s end to end. 4: stdin and `--file` work, the file is in `modules/productivity/inbox/<id>/`. 5: `inbox_changed` `created` arrives. 6: «добавь в задачи: позвонить Олегу…» — the model chose `task_add` (next action, due today 14:00) rather than `inbox_add`; «запиши во входящие: …» used `inbox_add`; both asked for approval. 7: with the module off the model had no task tools; items kept. 8: `lh inbox rm` removed items and the attachment directory. Findings: `lh inbox list` prints UTC times; approval texts are English.

## 7. Live-check fixes (2026-12-02)

- [x] 7.1 `lh inbox list`, `lh inbox show` (and `lh threads`) print times in the user's zone (`time.tz` from `GET /v1/settings`, else the system zone) instead of UTC; scenario "Times in the user's zone" (`crates/lh-cli/tests/capture.rs` `times_in_the_users_zone`, unit tests in `crates/lh-cli/src/localtime.rs`)

5.2 was done in `add-telegram-bot` (live capture from the bot passed 2026-12-02 09:19), 5.3 in `add-tasks-clarify`.

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 5.1 global hotkey ⌥⇧Space (not built; next desktop UI change).
