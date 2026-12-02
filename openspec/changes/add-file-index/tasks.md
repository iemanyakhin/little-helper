## 1. Crate lh-index

- [x] 1.1 Schema (path, name, text with the `lh` stemming tokenizer, locators, kind, format, project, mtime), versioned directory, SQLite manifest
- [x] 1.2 Chunks never crossing units, context first, per-block locators; unit test `chunks_never_cross_units`
- [x] 1.3 Walk with ignore rules, `wants`, `reachable`; test `ignore_rules`
- [x] 1.4 Sync and update (size/mtime → BLAKE3, projects, removals, parallel reads, batch commits, cancel); tests `incremental_update_on_file_change`, `broken_files_are_errors_not_failures`
- [x] 1.5 Search (stems on text and boosted names, filters, best line, cell refinement, snippets, UTF-16 highlights); tests `scenario_8_budget_cited_by_cell`, `search_ranking_ru_en`, `filters_by_project_and_kind`, `utf16_offsets`
- [x] 1.6 Watcher with debounce; test `watcher_picks_up_changes`
- [x] 1.7 Performance test `performance_1000_files` (ignored; release): 1.33 s for 1,000 files, query p95 3.0 ms (design §7)

## 2. Daemon

- [x] 2.1 Settings `index:` with validation; test `index_settings_validation`
- [x] 2.2 `files.rs`: roots (settings + projects), exclusions, background sync loop with kicks (settings, workspaces, API), progress, watcher, status, search grouped by file
- [x] 2.3 API `files_api.rs`, feature `files`; tests `index_api_round_trip`, `index_progress_over_sse`, `project_folders_are_indexed_automatically`
- [x] 2.4 Tool `files_search`; test `ask_about_the_budget_through_the_agent`

## 3. CLI

- [x] 3.1 `lh index status|add|rm|rebuild`, `lh search`; tests `index_cli_round_trip`, `search_filtered_by_project`

## 4. Checks and live check

- [x] 4.1 fmt, clippy -D warnings, `cargo test --workspace`, `openspec validate --all --strict` (clean worktree at 160b3a5)
- [x] 4.2 Live: scratch daemon (temp `LH_HOME`, memory secret store, mock model) with a temp project of generated files; «итоговый бюджет» answered with citations; recorded below

### Live check (2026-12-02 21:42 MSK, MacBook Pro M4, debug build)

Setup: `LH_HOME=/tmp/lh-live-w2 LH_SECRET_STORE=memory LH_LISTEN=127.0.0.1:38997 target/debug/lhd`; `providers.yaml` with a `mock` chat-completions provider (`key: none`) served by a scripted Python model (files_search → office_read → answer built from the tool output); files from `cargo run -p lh-office --features fixtures --example sample_project -- "$LH_HOME/Projects/Аналитика продаж Q4"`. No Keychain access, the user's data dir untouched.

1. `POST /v1/workspaces/adopt {confirm: true}` → the project folder became an index root (`source: project`) and was synced automatically: 6 files, 11 chunks, 102 ms, watcher on.
2. Message «итоговый бюджет» → `files_search {query: "итоговый бюджет"}` (no approval) returned «Бюджет.xlsx, Лист1!A4 … C4: 1234500 (=SUM(C2:C3))» first; `office_read {locator: "Лист1!A1:C4"}` (no approval) returned the rows with addresses; the answer: «Итоговый бюджет Q4: план 1200000, факт 1234500 (Бюджет.xlsx, Лист1!B4 и Лист1!C4).» Journal: user_message, turn_started, tool_call/tool_result ×2, assistant_message, turn_finished — no approval_requested.
3. `GET /v1/search?q=итоговый бюджет` → 1 ms; groups «Бюджет.xlsx» (Лист1!A4) and «Заметки.md» (строка 3).
4. Appended «Склад в Твери подорожал…» to `Заметки.md`: about 2 s later `GET /v1/search?q=склад` found «Заметки.md, строка 11» (watcher + debounce, no manual sync).

