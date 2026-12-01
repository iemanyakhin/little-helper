## Why

Phase 1 ends with a usable desktop app (concept §4, §8): the user should chat with models, see tool activity, approve risky actions and capture a quick request without a terminal. ADR 0005 fixed the shape: `lhd` is a separate service, the Tauri app is a thin client that talks to it only through Rust commands.

## What Changes

- `apps/desktop`: Tauri 2 app (macOS first, Linux builds) with a plain HTML/JS UI (no framework, ADR 0005 §4).
- Rust side owns the daemon connection: reads the API token, proxies requests, and forwards the thread SSE stream to the webview through a Tauri channel; the token never reaches JavaScript.
- Startup: if the daemon is not reachable, the app offers to install and start the background service (same code as `lh service install`), pointing at the `lhd` bundled with or next to the app.
- Main window: thread list, chat with streaming answers, model picker, stop button, collapsed tool activity, approval cards (allow / deny / allow for this thread), error banners.
- Quick ask window on a global shortcut (⌥⇧Space by default): one input, sends to a new thread, shows the streamed answer, "open in main window".
- Single instance; window state remembered.
- Daemon: `GET /v1/models` (configured providers, models, key status, ChatGPT plan catalog) and `GET`/`PATCH /v1/settings` for `default_model`, so clients don't parse local files.
- Workspace: desktop crate is a workspace member but not a default member; CI builds it in a separate job.

Out of scope: memory screens, GTD/productivity screens, simple/pro modes, auto-update, signing/notarization, release bundles (CI artifact only), mobile/PWA.

## Capabilities

### New Capabilities
- `desktop-app`: startup and service handling, main window chat, approvals, quick ask, single instance, security boundary between webview and daemon.
- `daemon-models`: model listing and default-model settings over the daemon API.

### Modified Capabilities
None.

## Impact

New `apps/desktop` (Tauri 2, plugins `global-shortcut`, `single-instance`, `window-state`); `lhd` gains two endpoints; `Cargo.toml` `default-members`; CI job `desktop` (macOS build; Linux build with webkit2gtk deps).
