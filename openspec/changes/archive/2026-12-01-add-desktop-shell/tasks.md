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

- [x] 3.7 First-run default model: main-window chooser (usable models first, saved via PATCH /v1/settings); quick ask shows prompt instead of sending; node test `quick_ask_without_default_model`
  - Done 2026-12-01: `defaultModelChoice` (format.js; key `ok`/`signed_in`/`not_needed` first, first one preselected) feeds a dialog shown by the main window when `default_model` is unset; quick ask checks `get_settings` first (`quickask.js`) and shows "Выберите модель по умолчанию" with a button calling the new `choose_model` command (shows the main window, emits `choose-model`). Tests: `quick_ask_without_default_model`, chooser preselection.
- [x] 3.8 Fix from the live check (2026-12-01): an approval-gated tool line was rendered above its approval card ("fs_write … · готово" before the card), as if the write ran before approval. The reducer now moves the call's tool line below the card on `approval_requested` (status "ждёт разрешения" until resolved; denied → "отменено") and `tool_result` updates it in place, also on journal replay. Node test "approval_requested before tool_result: the tool line follows the approval card".

## 4. CI and verification

- [x] 4.1 CI job `desktop` (macOS + Ubuntu deps) and node tests; fmt, clippy, tests, `openspec validate --all --strict`
- [x] 4.2 Live with the user on macOS (debug build): start with no service → "Start service"; chat streamed answer; stop; `fs_write` approval card; quick ask via ⌥⇧Space; second launch focuses the first; then `lh service uninstall` if the user wants
  - 2026-12-01 (agent, partial, not the desktop UI): after the `lh-client` refactor, signed dev build (`scripts/build-dev.sh`), `lhd` in the foreground of a shell with the real data dirs, `lh chat -m chatgpt/gpt-6-luna "Ответь одним словом: какой цвет у неба днём?"` streamed "Голубой" (1 request, tokens in 882 / out 8); `lh threads` lists it first and `lh thread show` prints the transcript; `lhd` stopped afterwards. `lh-desktop` debug build started and quit cleanly with a temp `LH_HOME` and no daemon (smoke only, UI not inspected). The UI steps above still need the user.

  - 2026-12-01 live (user): quick ask with no `default_model` showed the raw daemon error `[invalid_request] no model given…` — UX gap, task 3.7 added; `default_model: chatgpt/gpt-6-luna` set manually in settings.yaml to continue the check.
  - 2026-12-01 live (user, debug build on macOS): streamed answers, time_now tool, fs_write approval card with diff → allowed, Stop keeps partial answer, quick ask via ⌥⇧Space answers, second launch focuses the running window, first-run default-model chooser appears, tool line now below the approval card (after fix 8b77fb9). Gotcha: a still-running old instance hides a new build (single-instance) — quit it first.
