# Tasks

## 1. Daemon API

- [x] 1.1 `GET /v1/models`, `GET/PATCH /v1/settings` in `lhd`
- [x] 1.2 Tests: missing key shown, change default model, unknown provider rejected

## 2. Client library

- [x] 2.1 Extract `lh-client` (token discovery, requests, SSE follow with resume) from `lh-cli`; CLI uses it; existing CLI tests pass unchanged

## 3. Desktop app

- [x] 3.1 `apps/desktop` skeleton (Tauri 2, plugins global-shortcut, single-instance, window-state), workspace `default-members`, CSP and capabilities
- [x] 3.2 Rust commands incl. `follow` over a Channel, `install_service`; tests against in-process `lhd`: token not exposed, daemon down then installed (fake service manager), daemon already running
- [x] 3.3 UI main window: thread list, transcript, composer with model picker, streaming, tool items, error banner, stop
- [x] 3.4 Approval cards
- [x] 3.5 Quick ask window + shortcut setting; single instance
- [x] 3.6 UI logic tests with `node --test` (event reducer: streamed answer, stop, approval card states, resume without duplicates)

## 4. CI and verification

- [x] 4.1 CI job `desktop` (macOS + Ubuntu deps) and node tests; fmt, clippy, tests, `openspec validate --all --strict`
- [ ] 4.2 Live with the user on macOS (debug build): start with no service → "Start service"; chat streamed answer; stop; `fs_write` approval card; quick ask via ⌥⇧Space; second launch focuses the first; then `lh service uninstall` if the user wants
  - 2026-12-01 (agent, partial, not the desktop UI): after the `lh-client` refactor, signed dev build (`scripts/build-dev.sh`), `lhd` in the foreground of a shell with the real data dirs, `lh chat -m chatgpt/gpt-6-luna "Ответь одним словом: какой цвет у неба днём?"` streamed "Голубой" (1 request, tokens in 882 / out 8); `lh threads` lists it first and `lh thread show` prints the transcript; `lhd` stopped afterwards. `lh-desktop` debug build started and quit cleanly with a temp `LH_HOME` and no daemon (smoke only, UI not inspected). The UI steps above still need the user.
