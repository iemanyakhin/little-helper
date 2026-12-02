## Why

Phase 3 item A6 (docs/plans/phase-3.md): the chat, approvals, memory and quick ask screens still run as the legacy plain-JS pages (`apps/desktop/ui/public/legacy`) next to the new React design system (`add-design-system`). They move onto the design system with the look of the approved prototypes (`docs/design/prototypes`), without changing behaviour, and the app gets one shell with a sidebar and ⌘K navigation. The new settings and module APIs (`add-module-registry-and-settings`) get a first Settings page.

## What Changes

- Main window: one React shell — sidebar (new chat, Чат, Память with the review badge, Настройки, the thread list, «Старый интерфейс»), header with ⌘K and the mode switch, hash routes `#/chat[/<thread>[/<seq>]]`, `#/memory[/<fact>]`, `#/settings`, `#/components`; the service screen and the first-run model choice before/over it.
- Chat ported to React: streaming, tool-call lines, approval cards (allow / deny / allow for this thread, diff or command, `memory_remember` fact), Stop, model picker, «Использованы факты (N)», error and reconnect banner, source-link highlight. The legacy view-state logic (`stream.js`, `format.js`, `memory.js`, `quickask.js`) is ported to TypeScript with the same rules.
- Memory screen ported: facts with search and kind filter, edit / forget / pin / private / history / erase (confirmed), proposed facts (accept with edited text, reject), MCP and thread sources.
- Quick ask window ported: a second Vite entry `quick.html`; the Tauri quick window loads it.
- Settings page (basic): default model and provider key states, quick ask shortcut, modules from `GET /v1/modules` with module and part switches, mode and theme.
- Two app commands: `list_modules` and `set_module` (a module or part flag through `PATCH /v1/settings`; no general settings write from the webview).
- Tests: the legacy scenario tests are ported to Vitest against a fake app bridge (`src/testing/fake-tauri.ts`, a scripted daemon behind `window.__TAURI__`), plus Playwright WebKit runs of every screen under the app CSP with axe checks and screenshots.
- Legacy pages stay unchanged and reachable through «Старый интерфейс» until the user approves the new screens.

Out of scope: capture to Inbox from the quick ask window (B3 hotkey work), new screens (Today, Inbox, Goals), settings beyond the basic page, visual regression baselines (screenshots are artifacts only), removing the legacy pages.

## Capabilities

### New Capabilities
- `desktop-shell`: the main window shell and navigation, the migrated screens on the design system with unchanged behaviour, the legacy link, the Settings page with module switches.

### Modified Capabilities
- `design-system`: "Desktop app serves the new UI" — chat, memory and quick ask are now the new screens; the legacy pages are reachable through one link.

## Impact

`apps/desktop/ui` (new pages, `quick.html`, `src/lib/chat/*`, `src/lib/memory.ts`, fake bridge, tests, e2e), `apps/desktop/src-tauri` (`list_modules`, `set_module`, capability, quick window URL `quick.html`, `build.rs` placeholder `quick.html`). No new dependencies.
