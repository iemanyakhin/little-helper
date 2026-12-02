## 1. Daemon

- [x] 1.1 Settings `ui.mode` (`simple`|`extended`) and `usage.prices` with validation; tests `mode_saved`, `invalid_prices_rejected` (`crates/lhd/src/settings.rs`)
- [x] 1.2 `EventKind::GrantRevoked`; `thread_grants` / `grants_in_force` honour revocations; `Threads::revoke_grant`; `lh thread show` prints it
- [x] 1.3 `GET /v1/usage`, `GET /v1/activity`, `GET /v1/permissions`, `POST /v1/threads/{id}/grants/{tool}/revoke` (`insights.rs`, `insights_api.rs`, `store/insights.rs`, wire types in `lh-proto/src/insights.rs`)
- [x] 1.4 Tests: `crates/lhd/tests/insights.rs` (tokens and cost per model and unpriced model, turns of all threads newest first, thread-wide approval listed, revoked tool asks again, revoking a tool that is not granted); unit `insights::tests` (old turns outside the window, local days, status fold)

## 2. App commands

- [x] 2.1 `set_ui_mode`, `usage`, `activity`, `permissions`, `revoke_grant`, `mcp_log`, `memory_search`, `memory_reindex`, `inbox_list`, `inbox_suggestions`, `inbox_clarify`, `inbox_accept`, `inbox_reject`, `tasks_list`, `tasks_now` (core, commands list, capability; `tasks_now` added with 5.4)
- [x] 2.2 Tests `switching_writes_the_setting`, `extended_screen_commands` (`src-tauri/tests/commands.rs`)

## 3. Screens

- [x] 3.1 Mode sync with `ui.mode` (`useModeSync`); routes; sidebar items Сегодня / Входящие / Действия; Extended section; ⌘K commands for all screens
- [x] 3.2 Активность with trace; Модели и расход; Разрешения with revoke; Журнал MCP with client filter; Отладка памяти with scores and reindex
- [x] 3.3 Сегодня (preliminary selection, marked), Входящие (suggest / accept / reject; Extended: model, reason, resolved date), Действия (by context; Extended: table)

## 4. Tests

- [x] 4.1 Fake bridge: new commands with state (grants folded from the journal, activity from threads, search scores, Inbox → tasks)
- [x] 4.2 Vitest `src/pages/ui-modes.test.tsx`: mode follows the settings, switching writes the setting, section only in Extended mode, open a trace, cost per model, revoke allow-for-thread, requests of external clients, search with scores, accept a suggestion, actions table in Extended mode, today counts
- [x] 4.3 Playwright WebKit `e2e/modes.spec.ts`: every new screen in light and dark with axe and screenshots; Simple mode flow

## 5. Verification

- [x] 5.1 `npm run lint`, `npm test`, `npm run build`, `npm run test:e2e`
- [x] 5.2 `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `openspec validate --all --strict`
- [ ] 5.3 Manual, by the user (the app reads the Keychain): open the app, switch modes, check the Extended screens against real data; set `usage.prices` for paid models
- [x] 5.4 After `add-tasks-lists` is on main: Today uses `GET /v1/now` and drops the preliminary note (`tasks_now` command; Vitest: today counts, extended today shows why an action is ranked)

## 6. Prototypes v1 and split cards

- [x] 6.1 Today, Inbox, Actions on the prototype rows and cards; ticking an action calls `task_complete` (new app command → `POST /v1/tasks/{id}/complete`; core, commands list, capability; `extended_screen_commands` checks it reaches the daemon)
- [x] 6.2 Split cards (add-clarify-split): every part with its chips and warnings, accept all parts, edit one part (`inbox_accept` with `request.parts`), reject one part (`inbox_reject` with `part`), incomplete warning, «Принять все предложения» skips incomplete cards; `inbox_accept` / `inbox_reject` commands take the request / part
- [x] 6.3 Actions: context filter, Waiting and Someday lists
- [x] 6.4 Fake bridge: parts on accept and reject, `task_complete`, `usage` per period, thread status `waiting_approval`, `productivity` option
- [x] 6.5 Vitest `src/pages/prototype-v1.test.tsx`: accept a split card, edit one part, reject one part, incomplete card left out of accept all, tick an action done, context filter

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 5.3 Simple/Extended modes and Extended screens on real data; Inbox screen with cards (clarify → accept all); Today screen (calendar, brief, what now); app icon in the Dock; optional `usage.prices`.
