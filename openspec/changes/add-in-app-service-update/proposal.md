## Why

UX research December 2026 (§5.2, findings H2, H23; backlog P0-2): when the app is newer than the running service, screens like «Люди» are replaced by «Обновите её в Терминале: `lh service update`», and the update then raises up to three macOS Keychain dialogs nobody explained.

## What Changes

- The outdated-service banner gets «Обновить службу». Before anything runs, an own dialog explains the Keychain prompt: «macOS спросит один раз — нажмите „Разрешать всегда“; так бывает, пока сборка не подписана Apple Developer ID». Then the steps «Копирую новую службу → Перезапускаю → Проверяю, что всё работает» and the result «Служба обновлена до X». If a turn is running, the update waits for it to end.
- The update runs the same logic as `lh service update`, including signing an ad-hoc build with the dev identity (`update_service` app command with a progress channel).
- Screens whose feature the service lacks show the banner's text and the same button instead of a Terminal command; their menu items carry a «needs update» dot.
- Settings → «Служба и обновления»: state and version (service vs app), «Обновить службу» when outdated, the reason for the Keychain prompts; path, pid, API and missing features in Extended mode (`service_info`).

## Capabilities

### New Capabilities
- `in-app-service-update`: updating the background service from the app.

## Impact

Desktop Rust (`core::onboarding::{update_service, service_info}`, `DaemonStatus.app_version`), desktop UI (`components/lh/service-update.tsx`, `components/lh/outdated.tsx`, Settings section, ⌘K «Обновить службу»), `lh-core` error texts.
