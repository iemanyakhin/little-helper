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

## Deviations during implementation

1. **SSE parser moved to `lh-proto::sse`** (`lh-models` re-exports it as `lh_models::sse`). `lh-client` needs it, and depending on `lh-models` would compile `jsonschema`, OAuth and model protocols into the desktop app for one parser.
2. **`lh-client` also holds the service install** (`lh_client::service::{Ctx, install}`), moved from `lh-cli`, so the app and `lh service install` share it. The CLI keeps its own `lhd` lookup (`--lhd` or next to `lh`); the app searches next to its executable (where a bundled sidecar lands), then, in debug builds only, `target/debug/lhd` of the checkout.
3. **Stream items** are `{event}`, `{delta}` or `{reconnecting: {error}}`; the last tells the UI the connection broke (banner) while `follow` reconnects with backoff (250 ms doubling to 5 s) from the last committed seq. `lh chat` keeps a single, non-resuming stream, as before.
4. **Commands added** to the list in §2: `unfollow`, `get_shortcut`, `set_shortcut`, `hide_quick`, `open_in_main`. `send_message` without a thread id creates the thread first, titled after the first line of the text (≤ 60 characters), because the daemon does not title threads. A window has at most one `follow` (keyed by window label); a new one replaces it. Text deltas are ephemeral: deltas sent before the window subscribed are not replayed, the committed `assistant_message` fills them in.
5. **Capabilities:** the app's commands are declared with `tauri_build::AppManifest` and granted one by one (`allow-<command>`), plus `core:default` for IPC, channels and events. The three plugins are used from Rust only, so no plugin permission is granted to the webview. CSP also has `style-src 'self'`, `img-src 'self' data:` and `freezePrototype`; still no loopback `connect-src`.
6. **`GET /v1/models` key states:** a secret-store read error maps to `missing` (static keys) or `signed_out` (OAuth) with a `key_error` text (no secret); a failed or slow (10 s) catalog gives `catalog_error` instead of failing the request. `ModelClient` gained `providers()` and `has_provider()` with defaults, so test fakes keep compiling.
7. **`PATCH /v1/settings`** edits only the top-level `default_model:` line (or adds it first), keeping comments and other keys, then writes atomically. A `settings.yaml` that does not parse is left untouched and the request fails with 500 `settings_write`.
8. **Quick ask shortcut** is stored in `<config>/desktop.json` (`quick_shortcut`), not in `settings.yaml`: only the app reads it. A shortcut that cannot be registered is reported in the settings dialog (`get_shortcut` returns `registered: false` and the error); the previous one stays active.
9. **Closing the main window hides it** (the app keeps the shortcut); the Dock icon (macOS `Reopen`) or a second launch shows it again. Window state is saved by the plugin in Tauri's app config dir, not in the Little Helper config dir.
10. **Tests:** `lhd` has a `testing` feature (scripted offline `EchoModel`, a `note_write` tool with risk `write`, `TestDaemon`) used by `lh-client` and `lh-desktop` tests; "Daemon down then installed" uses a fake `ServiceManager` whose `load` starts that daemon. The single-instance scenario has no automated test (needs two GUI processes); it is in the live check 4.2.
11. **CI:** `cargo test --workspace` includes non-default members, so the `rust` job runs `--workspace --exclude lh-desktop`; the `desktop` job builds, lints and tests `lh-desktop` and runs the node tests on macOS and Ubuntu.

## Risks / Trade-offs

- [No automated UI e2e on macOS] → reducer/unit tests + scripted live checklist.
- [Tauri build memory on 8 GB] → debug only locally, `-j2`; release/bundle in CI.

## Open Questions

None blocking.
