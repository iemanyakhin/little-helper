## Why

Phase 3 (docs/plans/phase-3.md, item A2) needs one design system before the screens are redesigned (A6) and before the new module screens (B3–B7) are built. Today the desktop webview is about 1700 lines of plain HTML/JS with ad-hoc CSS; the approved look lives only in static prototypes (`docs/design/prototypes`) and tokens (`docs/design/tokens/tokens.json`). ADR 0007 (draft) recommends React 19 + shadcn/ui (Radix). This change builds the system on that stack on a separate branch (`ui/design-system-react`), so it can be dropped if the Svelte option is chosen.

## What Changes

- `apps/desktop/ui` becomes a React 19 + TypeScript + Vite + Tailwind v4 project with shadcn/ui-style components on Radix (`radix-ui`, `cmdk`).
- Design tokens: `docs/design/tokens/tokens.json` stays the single source of truth; `scripts/tokens.mjs` generates `src/styles/tokens.css` (CSS variables `--lh-*`, light and dark), the build fails when the file is stale, and a test checks WCAG contrast of every text role in both themes.
- Theming: follows the OS by default, manual override (light / dark / system) kept on the device, applied as `data-theme` on `<html>`.
- Simple / Extended mode infrastructure: one global switch (Simple by default), a hook and a gate component for Extended-only content, a ⌘K command; approvals look the same in both modes.
- Components: Button, Input, Textarea, Select, Switch, Dialog, Popover, Tooltip, Command palette, Tabs, Badge, Card, Toast, Skeleton, ScrollArea, Sidebar layout, Approval card, Tool-call line, Message bubble; a dev page «Компоненты» shows them all in both themes and both modes.
- Tooling: ESLint (typescript-eslint, `eslint-plugin-react-hooks`), Vitest + Testing Library (jsdom), one Playwright WebKit smoke test (both themes, axe accessibility check, Tauri CSP).
- Desktop: Tauri embeds the built UI (`ui/dist`); the current screens move unchanged to `ui/public/legacy/` and stay reachable from the new shell; the quick ask window loads `legacy/quick.html`. Events from the quick ask window (`open-thread`, `choose-model`) reach the legacy chat through the shell.

Out of scope: redesign or migration of the existing screens (A6, `redesign-desktop-shell`), new screens, i18n, high-contrast theme, compact density, persisting the mode in daemon settings (needs a settings key; the mode store has an adapter for it), virtualized lists.

## Capabilities

### New Capabilities
- `design-system`: tokens as source of truth, generated CSS variables, contrast and accessibility baseline, theming, Simple/Extended mode switch, the component set and its gallery, how the desktop app serves the new UI next to the legacy screens.

### Modified Capabilities
None. `desktop-app` requirements stay true as written: the legacy screens keep their behaviour, the CSP keeps no loopback `connect-src`.

## Impact

`apps/desktop/ui` (new project, legacy files moved to `public/legacy/`, legacy tests to `tests/legacy/`), `apps/desktop/src-tauri` (`tauri.conf.json` frontendDist `../ui/dist`, `build.rs` placeholder when the UI is not built, quick window URL), CI (`npm ci`, lint, tests, build before the Tauri build). New npm dependencies (React, Radix, cmdk, Tailwind, Vite, Vitest, ESLint, Playwright, axe-core); no new Rust dependencies.
