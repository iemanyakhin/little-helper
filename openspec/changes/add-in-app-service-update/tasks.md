## 1. App (Rust)

- [x] 1.1 `Core::update_service` (shared signing, steps callback, wait for health), `service_info`, `DaemonStatus.app_version`; Tauri `update_service` with a `Channel<String>`; desktop tests `update_from_the_banner` («Update from the banner»), `update_without_installed_service` («Update without an installed service»)

## 2. UI

- [x] 2.1 `UpdateServiceButton` (explanation, wait for a running turn, steps, result), banner and notice with the button, nav dot, ⌘K «Обновить службу»
- [x] 2.2 Settings «Служба и обновления»
- [x] 2.3 Vitest `compat.test.tsx` «Update from the banner…», «…shows the update button instead of a raw error» («Screen needing a missing feature»); `wizard.test.tsx` «Service section…» («Update from Settings»); `people-page.test.tsx`
- [x] 2.4 Playwright `e2e/compat.spec.ts` (both themes, axe on the dialogs), `e2e/review.spec.ts` settings sections

## 3. Live check (user)

- [ ] 3.1 With a newer app build than the service: press «Обновить службу», answer the Keychain dialog «Разрешать всегда», see «Служба обновлена до …»
