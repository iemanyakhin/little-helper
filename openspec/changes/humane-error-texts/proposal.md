## Why

The UX research of December 2026 (`docs/design/ux-research-2026-12.md`, findings H3, H4, H22, T4; backlog P0-3) found that every failed command shows `[code] message` in English (`[not_found] no workspace undefined`), the «service not running» screen prints a raw `connection refused`, and Telegram answers with internals («лимит хода (agent.* в settings.yaml)», «подробности в журнале lhd», `lh module enable productivity`). A non-technical person cannot tell what happened or what to do.

## What Changes

- One catalog of human error texts in `lh-core` (`errors.rs`): for every error code of the daemon, the model client and the app (`not_found`, `module_disabled`, `no_model`, `service_outdated`, `auth`, `secret_store_timeout`/`keychain_timeout`, `network`/`timeout`, `rate_limit`/`rate_limited`, `billing`/`budget`, `invalid_request`, `limit`, `interrupted`, …) a title (what happened), an app hint (what to do, no commands or paths) and a CLI hint (may name a command), in Russian and English. Aliases map other spellings; unknown codes get the `internal` entry.
- Desktop app: errors show the title and hint, with one action button where there is one («Открыть настройки», «Открыть «Расширения»», «Повторить»); the raw `[code] message` only in Extended mode under «Подробности для разработчика». Validation codes (`invalid_request`, `conflict`, `ambiguous`) keep the daemon's message after the hint because it names the wrong field. The «service not running» screen shows the raw reason only in Extended details. The texts reach the UI through a generated copy (`apps/desktop/ui/src/lib/catalog.gen.json`) that an lh-core test keeps in sync.
- CLI: failures print the title, «Что сделать: …» and «Подробности: [code] message» (`--json` unchanged).
- Telegram: failed answers say what happened and what to do without classes, paths or commands; other bot texts lose `lh …` commands and «журнал lhd».

## Capabilities

### New Capabilities
- `error-texts`: human error texts for app, CLI and Telegram.

## Impact

`lh-core` (`errors`, `ui_catalog` test, Telegram strings in the i18n catalog), `lhd` (`telegram::chat::failure_text`), `lh-cli` (`lang::error_lines`, `chat::report`, turn failures, `lh ask`, `clarify`), desktop UI (`lib/errors.ts`, `components/lh/error-notice.tsx`, `commandError`/`errorText`, chat turn errors, service screen).
