## Context

ADR 0005 and the Tauri spike (`spikes/tauri/`): debug build ~63 s cold / ~4 s incremental with `-j2`, `.app` 6.8 MB, idle RSS ~70 MB; global shortcut works without permission prompts; second instance re-registers the shortcut (needs single-instance); direct `fetch` from the webview fails on CORS (good) — use Rust commands. Daemon API: threads, events, SSE stream, approvals, stop, token auth with Origin allow-list (`tauri://localhost` allowed, but the webview will not call it directly).

## Decisions

1. **Layout:** `apps/desktop/src-tauri` (crate `lh-desktop`, workspace member, excluded from `default-members`) and `apps/desktop/ui` (static `index.html`, `quick.html`, ES modules, CSS; no bundler, `withGlobalTauri`). JS kept small and testable: pure modules (`stream.js` event reducer, `format.js`) unit-tested with Node's built-in `node --test` (no npm deps).
2. **Daemon client:** reuse the HTTP client code from `lh-cli` by moving it into a small library crate `lh-client` (token discovery, typed requests, SSE parsing) used by both CLI and desktop. Commands: `health`, `list_threads`, `get_events`, `send_message`, `stop`, `resolve_approval`, `list_models`, `get_settings`, `set_default_model`, `follow(thread, after, channel)`, `install_service`.
3. **Streaming:** `follow` spawns a task reading `/stream?after=`; each SSE event is sent through `tauri::ipc::Channel<ThreadEvent>`; on disconnect it retries with backoff from the last committed seq (the daemon guarantees no gaps/dupes).
4. **Service install** calls `lh-platform::autostart` directly; `lhd` path: bundled sidecar (`bundle.externalBin`, later) → sibling of the app executable → `target/debug/lhd` in dev.
5. **Security:** CSP `default-src 'self'; connect-src ipc: http://ipc.localhost`; capabilities limited to our commands + the three plugins; no shell/fs plugins.
6. **UI:** system font, light/dark by OS, three regions (thread list, chat, composer); approval cards inline; Russian strings for now in one `strings.js` (i18n later).
7. **Daemon endpoints** `/v1/models`, `/v1/settings` implemented in `lhd` with the existing registry/settings code; settings writes are atomic.
8. **CI:** new job `desktop` on macOS (`cargo build -p lh-desktop`) and Ubuntu (installs `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev`), plus `node --test apps/desktop/ui/tests`.
9. **Testing:** Rust commands tested against an in-process `lhd` (as CLI tests do); UI logic via node tests; end-to-end UI by a live check with the user (WebDriver for Tauri on macOS is not available).

## Risks / Trade-offs

- [No automated UI e2e on macOS] → reducer/unit tests + scripted live checklist.
- [Tauri build memory on 8 GB] → debug only locally, `-j2`; release/bundle in CI.

## Open Questions

None blocking.
