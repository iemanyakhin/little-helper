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
