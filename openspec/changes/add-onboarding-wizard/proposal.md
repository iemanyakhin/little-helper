## Why

UX research December 2026 (`docs/design/ux-research-2026-12.md` §5.1, §5.3, finding H1, task 1; backlog P0-1): a non-technical person cannot get to a first answer without the Terminal — `scripts/build-dev.sh`, `lh service install`, `lh login chatgpt`, `lh secret set`, `lh calendar connect eventkit`. The chat only says «добавьте ключ (`lh secret set <провайдер>`)», and the macOS Keychain dialogs appear without any explanation.

## What Changes

- A first-run wizard in the desktop app (prototype v2 `docs/design/prototypes-v2/wizard.html`), 5 steps: **Служба** (explanation of the Keychain dialog *before* it, then «Установить службу» running the same logic as `lh service install`, including signing an ad-hoc build with the dev identity, with steps), **Кто отвечает** (ChatGPT sign-in through the daemon with browser and progress / API key stored through the daemon secrets API / this Mac via Ollama), **Модель** (default model, the first usable one preselected), **Что включить** (productivity and goals with one-line explanations; the calendar with an explanation of the macOS prompt before the daemon asks EventKit), **Попробуйте** (three first requests that open the chat).
- The wizard opens by itself on the first start (service not running or no default model) until it is finished or skipped; later from Settings → Общие → «Настроить заново» and ⌘K «Настроить заново». Every step reads the current state first, so a re-run changes nothing already set up.
- Daemon: `GET /v1/auth/chatgpt` and `POST /v1/auth/chatgpt/login` (feature `chatgpt_login`): the daemon runs the `lh login chatgpt` flow with its own secret store and opens the browser; responses carry accounts without tokens and the URL without `id_token_hint`.
- App commands: `chatgpt_status`, `chatgpt_login`, `calendar_connect_eventkit`; `install_service` signs an ad-hoc `lhd` like `lh service install` (shared `lh_client::service::{sign_fn, system_signer}`).
- Copy without Terminal commands: the no-model hint points to Settings.

## Capabilities

### New Capabilities
- `onboarding-wizard`: first-run wizard in the desktop app.

### Modified Capabilities
- `chatgpt-signin`: sign-in started by a client and run by the daemon.

## Impact

`lh-proto` (`auth`, `compat::CHATGPT_LOGIN`), `lhd` (`auth_api`, `Options::with_chatgpt`, `main`), `lh-client` (`service` signing helpers; `lh-cli` re-exports them), `lh-core` (error texts `not_installed`, `update_failed`, aliases), desktop Rust (`core::onboarding`, `onboarding_cmd`, capabilities), desktop UI (`pages/wizard.tsx`, `lib/onboarding.ts`, `strings-onboarding.ts`, `styles/onboarding.css`, route `#/welcome`, ⌘K commands, fake bridge).
