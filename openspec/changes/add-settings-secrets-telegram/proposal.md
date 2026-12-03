## Why

UX research December 2026 (§7 T2, finding H14; backlog P0-6): Settings say «Токен бота задаётся в терминале: `lh secret set telegram`», keys can only be set with `lh secret set`, and pairing needs `lh telegram pair` and typing `/start <код>` by hand.

## What Changes

- Settings → «Ключи и Telegram» (replaces «Telegram»): ChatGPT sign-in state; provider keys (OpenRouter, Anthropic, OpenAI, Kimi) with presence only, «Добавить ключ / Заменить / Удалить» through the daemon secrets API — values are never shown or returned.
- Telegram in two steps: paste the bot token (stored through the daemon, `telegram.enabled` turned on), then pair by a deep link `https://t.me/<bot>?start=<code>` and its QR code (SVG rendered in Rust with the `qrcode` crate), waiting for «Запустить», then the paired owner with «Отвязать».
- App commands `secrets_presence`, `secret_set`, `secret_delete` (refuse the ChatGPT token records `chatgpt:*`), `telegram_link`, `telegram_unpair`; `telegram.enabled` joins the keys the app may write.

## Capabilities

### New Capabilities
- `settings-secrets-telegram`: keys and Telegram pairing in Settings.

## Impact

Desktop Rust (`core::onboarding`, `qrcode` dependency, capabilities, `SETTING_KEYS`), desktop UI (`pages/settings-keys.tsx`, settings sections, fake bridge).
