## Context

ADR 0007 (draft) compares React 19 + shadcn/ui (Radix) with Svelte 5 + Bits UI and recommends React. The tokens (`docs/design/tokens/tokens.json`, DTCG) and HTML prototypes (`docs/design/prototypes`) define the look: neutral blue accent, system SF font, light and dark themes by the OS. The desktop app (`apps/desktop`, Tauri 2) is a thin client: the webview has no network access to lhd and talks only to Rust commands (`desktop-app` spec). This change lands on the branch `ui/design-system-react`; if the stack decision goes to Svelte the branch is dropped, so nothing on `main` depends on it.

## Goals / Non-Goals

Goals: one token pipeline from `tokens.json`; a component set that A6 and B3–B7 build screens from; theme and mode infrastructure; accessibility checked automatically; the app builds and runs with the new UI while every existing screen keeps working.

Non-goals: migrating screens (A6), new screens, i18n, high-contrast theme, compact density, mode in daemon settings, virtualized lists.

## Decisions

1. **Layout.** `apps/desktop/ui` is the Vite project (ADR 0007 suggested `apps/desktop-ui`; keeping the existing directory avoids moving the Tauri config and capabilities). Legacy files move unchanged to `public/legacy/` (Vite copies `public/` as is, so they keep their relative imports and are served at `legacy/…`); their node tests move to `tests/legacy/`.
2. **Tokens.** `scripts/tokens.mjs` reads `tokens.json`, emits `src/styles/tokens.css` with a `--lh-` prefix (so token names such as `--radius-md` or `--font-sans` never collide with Tailwind's theme variables), theme roles under `:root` / `[data-theme='light']`, `[data-theme='dark']` and `prefers-color-scheme: dark` for `:root:not([data-theme='light'])`. The generated file is committed; `npm run build` starts with `tokens.mjs --check` (stale file or failed contrast fails the build). `docs/design/tokens/build.mjs` keeps generating the prototypes' CSS; both read the same JSON.
3. **Tailwind mapping.** `src/index.css` resets Tailwind's colour, text, radius and shadow namespaces and maps them onto role variables (`bg-surface`, `text-fg-2`, `border-line`, `bg-accent`, `text-danger-fg`, `text-body`, `shadow-1`, …). Raw palette utilities (`bg-blue-500`) do not exist, so components cannot bypass tokens. `cn()` uses a tailwind-merge extended with these keys (otherwise `text-body` and `text-fg` would be merged as two colours).
4. **Components.** Written in the shadcn/ui style (copy-in source, Radix primitives from the `radix-ui` package, `cmdk` for the palette, `cva` variants), without the `shadcn` package at run time. Variants follow the prototypes (`.btn`, `.badge`, `.card`, `.approval`): 28 px controls, 24 px small, danger as a secondary button with danger text (white on the dark-theme danger solid is 4.33:1, below 4.5:1). Toasts use Radix Toast (not sonner) so they need no injected stylesheet.
5. **Chat components.** Tool-call lines are a button with `aria-expanded` that mounts details only when open (ADR 0007: a Collapsible per line costs ≈ 10 MB per 400 lines). Approval cards handle ⌘Enter / Esc on the card itself (focus inside), not on `window`, so two pending cards never both react; the newest pending card can take focus (`autoFocus`). Message bubbles use `content-visibility: auto`.
6. **Theme.** `persisted()` store (localStorage adapter) with values `system | light | dark`; `system` removes `data-theme` and the saved value. `public/theme-init.js` (external, the CSP forbids inline scripts) applies the saved theme before the first paint.
7. **Mode.** Same store type with `simple | extended`, a `useMode()` hook and an `<Extended>` gate that does not mount its children in Simple mode. There is deliberately no "Simple only" gate: Extended adds, never removes (ui-research §5). The storage is an adapter, so the value can move into daemon settings later without touching components.
8. **Shell and legacy screens.** The new main page is a shell (sidebar, ⌘K, status bar in Extended mode) with Home and «Компоненты» (`#/components`, lazy-loaded). «Чат» and «Память» link to `legacy/index.html` and `legacy/index.html#memory`; the legacy chat gets a link back and reads `#thread=<id>`, `#memory`, `#new-thread`, `#choose-model` after start (`route.js`, unit-tested). The shell listens to `open-thread` / `choose-model` from the quick ask window and forwards to those hashes. The quick ask window loads `legacy/quick.html`.
9. **Tauri build.** `frontendDist` is `../ui/dist`, `beforeBuildCommand` runs `npm --prefix ui run build` for `tauri build`. `build.rs` writes a marked placeholder `dist/` (a redirect to the copied legacy screens) when the UI has not been built, so `cargo build`/`cargo test` never need Node; a real build is never overwritten. No `devUrl`: debug builds would otherwise require a running Vite server.
10. **CSP.** Radix injects small `<style>` elements (ScrollArea and Select viewports, scroll lock in dialogs); under `style-src 'self'` they are blocked and logged as violations. The CSP becomes `style-src 'self' 'unsafe-inline'` with `dangerousDisableAssetCspModification: ["style-src"]` (otherwise Tauri adds nonces and browsers then ignore `'unsafe-inline'`). Scripts stay `'self'` only; `connect-src` is unchanged (no loopback).
11. **Checks.** ESLint flat config with typescript-eslint and `eslint-plugin-react-hooks` 7 (`recommended-latest`, includes the React Compiler rules; `exhaustive-deps` is an error). TypeScript 6.0 because typescript-eslint 8 supports `<6.1` (the spike used TS 7). Vitest + Testing Library (jsdom) for components; one Playwright WebKit smoke file against `vite preview`, which serves the build with the CSP read from `tauri.conf.json`; axe-core runs in a context with CSP bypassed (injected scripts would be blocked).

## Risks / Trade-offs

- [WebKit in Playwright is not WKWebView] → same engine family; real-app check stays a manual step (task 6.3).
- [`'unsafe-inline'` styles widen the CSP] → only styles, scripts stay locked; the alternative (no Radix ScrollArea/Select/Dialog) costs more than it protects.
- [Two token generators] → both read one JSON; the prototypes' generator is a design artefact, the app's is checked in the build.
- [Branch may be dropped] → no `main` code depends on it; the legacy UI is untouched apart from the hash routes and a link.

## Implementation notes

Recorded while implementing (2026-12-01).

1. The Playwright smoke test found two real bugs fixed here: absolutely positioned descendants (screen-reader text, Radix hidden inputs) escaped the scroll container and made the whole document scroll (fixed: `main` and the sidebar are `relative`), and Tailwind's `outline-none` on inputs removed the focus ring (fixed: one global `:focus-visible` rule).
2. axe found a `aria-label` on a plain `div` and a non-focusable scroll region; fixed (`role="status"`, `tabIndex=0` on the ScrollArea viewport). Colour contrast passes in both themes.
