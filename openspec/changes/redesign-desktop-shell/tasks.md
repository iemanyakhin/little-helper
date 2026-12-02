## 1. Logic and bridge

- [x] 1.1 Port `stream.js`, `format.js`, `memory.js`, `quickask.js` to TypeScript with stable entry keys; port their tests to Vitest (`src/lib/**/*.test.ts`)
- [x] 1.2 Typed bridge `src/lib/api.ts` (commands, `follow` channel); view models for tool lines and approval cards (`src/lib/chat/view-models.ts`)
- [x] 1.3 Fake app bridge `src/testing/fake-tauri.ts` for Vitest and Playwright

## 2. App commands

- [x] 2.1 `list_modules`, `set_module` in `src-tauri` (core, commands list, capability); quick window loads `quick.html`; `build.rs` placeholder `quick.html`
- [x] 2.2 Test `toggle_the_productivity_module` (`src-tauri/tests/commands.rs`)

## 3. Screens

- [x] 3.1 Shell: sidebar with thread list and review badge, header with ⌘K and mode, hash routes, service screen, first-run model choice, `open-thread` / `choose-model` events, «Старый интерфейс»
- [x] 3.2 Chat: streaming, tool lines, approval cards (allow / deny / allow for thread, ⌘Enter / Esc), Stop, model picker, «Использованы факты (N)», banner, source-link highlight
- [x] 3.3 Memory: facts, search, kind filter, edit, forget, pin, private, history, erase with confirmation, proposed facts
- [x] 3.4 Quick ask window (`quick.html`)
- [x] 3.5 Settings page: default model, providers, shortcut, modules and parts, mode and theme

## 4. Tests

- [x] 4.1 Vitest scenarios against the fake: `src/pages/chat-page.test.tsx` (desktop-app: daemon down then installed, daemon already running, streamed answer, stop, approve a write, allow for this thread, pending approvals after reopen, quick ask events, first-run default model; memory-ui: facts shown under an answer), `src/pages/memory-page.test.tsx` (edit from the screen, source link, accept a replacement, erase), `src/pages/settings-page.test.tsx` (toggle the productivity module), `src/quick/quick-ask.test.tsx` (quick question, quick ask without default model), `src/app/App.test.tsx` (navigate from the sidebar and ⌘K, chat keeps streaming in the background, legacy interface reachable)
- [x] 4.2 Playwright WebKit (`e2e/screens.spec.ts`, `e2e/smoke.spec.ts`): every screen under the app CSP, axe in both themes, screenshots in `test-results/`

## 5. Verification

- [x] 5.1 `npm run lint`, `npm test`, `npm run build`, `npm run test:e2e`
- [x] 5.2 `cargo fmt --check`, `cargo clippy -p lh-desktop --all-targets -D warnings`, `cargo test -p lh-desktop`, `openspec validate --all --strict`
- [ ] 5.3 Manual, by the user (the app reads the Keychain): open the app, check chat, approvals, memory, settings, quick ask; approve the new screens or keep «Старый интерфейс»

## 6. Match prototypes v1 (user review 2026-12-02: the app did not look like the approved prototypes)

- [x] 6.1 `npm run compare` (`compare/compare.spec.ts`, `playwright.compare.config.ts`, data in `compare/data.ts`): every prototype page and its screen at 1440×900, DPR 1, light and dark, side by side in `test-results/compare/`
- [x] 6.2 `src/styles/screens.css`: the window frame, sidebar, status bar, screens, rows, cards, tabs, segmented control, settings, chat, approval card, composer and tables ported from `docs/design/prototypes/app.css` (role variables only); prototype icons in `components/lh/icons.tsx`; the Switch thumb was invisible (`bg-white` is not a token colour)
- [x] 6.3 Shell: 40 px title bar (search in the middle, «Нужно решение · N», where the default model runs, sidebar toggle ⌘\), sidebar of the prototype (productivity screens only with the module, counters, divider, «Расширенные», Настройки at the bottom), status bar with reported figures only; threads moved into the chat («Разговоры» menu, ⌘N); «Старый интерфейс» and «Компоненты» only in ⌘K; the mode switch only in ⌘K and Settings; Tauri overlay title bar (`titleBarStyle: Overlay`, drag regions, `core:window:allow-start-dragging`), window 1200×800
- [x] 6.4 Chat: thread header, activity line per turn, small Markdown subset, meta line (facts; Extended: model, tokens, duration, thread total), approval card of the prototype without the focus frame, compact composer, «Думаю…», Esc stops
- [x] 6.5 Settings with sections (Общие / Модули / Модели), segmented mode and theme; Memory with underline tabs and prototype cards; Extended screens on prototype tables, status dots, trace beside the table, spend bars
- [x] 6.6 Tests: `src/pages/prototype-v1.test.tsx` (activity line and meta line, Esc stops an answer, status bar shows only reported figures, tick an action), `src/app/App.test.tsx` (sidebar of prototypes v1, title bar announces a decision, hide the sidebar, legacy and gallery from ⌘K only), `src/pages/settings-page.test.tsx` (settings sections); e2e updated
- [x] 6.7 Remaining differences (no data from the daemon yet, left out instead of invented): goals and the goal page, background jobs and backup time in the status bar, route rules on «Модели и расход», the autonomy selector and attachments in the composer, the inspector of Actions, Memory history tab and fact scopes
- [x] 6.8 Today's calendar and morning brief (the daemon has them: add-calendar-read, add-daily-brief): read-only commands `calendar_today` (accounts, then today's events with `stale`/issues) and `brief_today` (`None` before the first brief) in `src-tauri` with `tests/commands.rs::today_calendar_and_brief_commands`; «Календарь» and «Утренняя сводка» blocks (`src/pages/today-calendar.tsx`) with honest states (not connected, unread, stale, empty only after a good read); `src/pages/today-calendar.test.tsx`, `e2e/today.spec.ts` (both themes, axe); compare data and the `today-brief` pair

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 5.3 manual check with the live daemon (chat, approvals, memory, settings, quick ask); decide whether to remove «Старый интерфейс».
