# Tasks

## 1. Project and tooling

- [x] 1.1 `apps/desktop/ui`: React 19 + TS 6 + Vite 8 + Tailwind 4 project; legacy screens moved to `public/legacy/`, their tests to `tests/legacy/`
- [x] 1.2 ESLint (typescript-eslint, react-hooks `recommended-latest`), Vitest + Testing Library, Playwright WebKit config against `vite preview` with the app CSP

## 2. Tokens and theming

- [x] 2.1 `scripts/tokens.mjs`: `tokens.json` → `src/styles/tokens.css` (`--lh-*`, light/dark/system), contrast pairs, `--check` in `npm run build`; Tailwind mapping in `src/index.css`
- [x] 2.2 Tests (`scripts/tokens.test.mjs`): `stale tokens detected`, `every role in both themes`, `contrast pairs pass`
- [x] 2.3 Theme store, `ThemeProvider`, `public/theme-init.js`; tests (`src/app/theme.test.tsx`): `follows the OS`, `manual theme kept`

## 3. Modes

- [x] 3.1 Mode store, `useMode`, `<Extended>`, ⌘K command «Расширенный режим», switch in the header
- [x] 3.2 Tests (`src/app/mode.test.tsx`): `simple by default`, `switch from the palette`, `approval in both modes`

## 4. Components

- [x] 4.1 Button, Input, Textarea, Select, Switch, Dialog, Popover, Tooltip, Command, Tabs, Badge, Card, Toast, Skeleton, ScrollArea, Kbd
- [x] 4.2 Sidebar layout, Approval card, Tool-call line, Message bubble, Privacy badge, Diff block
- [x] 4.3 «Компоненты» page (`#/components`)
- [x] 4.4 Tests: `gallery lists every component` (`src/pages/components-page.test.tsx`), `approval from the keyboard`, `tool-call line expands` (`src/components/lh/lh-components.test.tsx`), `palette finds a command typed in the wrong layout` (`src/app/App.test.tsx`)

## 5. Desktop integration

- [x] 5.1 Shell with links to legacy chat and memory; forwarding of `open-thread` / `choose-model`; legacy `route.js` + link back; quick window → `legacy/quick.html`
- [x] 5.2 `tauri.conf.json`: `frontendDist ../ui/dist`, `beforeBuildCommand`, CSP `style-src 'self' 'unsafe-inline'` + `dangerousDisableAssetCspModification`; `build.rs` placeholder when the UI is not built
- [x] 5.3 Tests: `legacy chat reachable`, `open a thread from quick ask` (`src/app/App.test.tsx`, `tests/legacy/route.test.js`, `e2e/smoke.spec.ts`)
- [x] 5.4 CI: `desktop-ui` job (lint, tests, build, Playwright WebKit); desktop job builds the UI before Tauri

## 6. Verification

- [x] 6.1 Smoke test (`e2e/smoke.spec.ts`): `UI under the app CSP`, `gallery passes an accessibility check` (light, dark)
- [x] 6.2 `npm run lint`, `npm test`, `npm run build`, `npm run test:e2e`; `cargo fmt --check`, `cargo clippy -p lh-desktop --all-targets -D warnings`, `cargo test -p lh-desktop`; `openspec validate --all --strict`
- [ ] 6.3 Manual: open the app (`cargo run -p lh-desktop` after `npm run build`), check the shell, ⌘K, legacy chat, quick ask → «Открыть в окне» (needs the user: the app reads the Keychain)

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 6.3 manual check of the app shell, ⌘K, legacy chat, quick ask → «Открыть в окне» against prototypes v1.
