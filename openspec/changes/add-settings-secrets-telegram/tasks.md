## 1. App (Rust)

- [x] 1.1 `secrets_presence`, `secret_set`, `secret_delete` (`writable_account`), `telegram_link` (`deep_link`, `qr_svg`), `telegram_unpair`, `telegram.enabled` in `SETTING_KEYS`; unit tests `deep_link_and_qr`, `app_writes_keys_not_token_records`; desktop tests `keys_from_settings` («Key set, replaced and removed from Settings»), `telegram_link_unpair_and_signin_source` («Pairing without a known bot»)

## 2. UI

- [x] 2.1 `pages/settings-keys.tsx` («Ключи и Telegram»), old Telegram section removed, texts without Terminal commands
- [x] 2.2 Vitest `wizard.test.tsx` «Key set, replaced and removed…», «Telegram: token, pairing link and QR, paired, unpair» («Token, pairing link and QR, unpair»); `review-reminders.test.tsx`
- [x] 2.3 Playwright `e2e/wizard.spec.ts` «settings: keys and Telegram pairing by QR» (both themes, axe)

## 3. Live check (user)

- [ ] 3.1 Scan the QR code with the phone, press «Запустить», see «Привязан» in Settings
