## ADDED Requirements

### Requirement: Keys in Settings
Settings SHALL list the provider keys with their presence only and SHALL set, replace and remove them through the daemon. No command result and no screen SHALL contain a secret value. The app SHALL refuse to write the ChatGPT token records.

#### Scenario: Key set, replaced and removed from Settings
- **WHEN** a key is stored twice, listed, and removed, and the app tries to write `chatgpt:oaiapp_1` or an empty value
- **THEN** presence follows the writes, no answer or screen contains the value, and the writes are refused with `invalid_account` and `invalid_request`

### Requirement: Telegram pairing by link and QR
Settings SHALL take the bot token, turn the bot on, and pair the phone with a one-time code shown as a `t.me/<bot>?start=<code>` link and its QR code; after the phone starts the bot the screen SHALL show the owner with «Отвязать».

#### Scenario: Token, pairing link and QR, unpair
- **WHEN** a token is saved, the phone starts the bot from the link, and the person presses «Отвязать»
- **THEN** `telegram.enabled` is set, the link and a QR image of it are shown, the owner appears, and unpairing is sent to the daemon

#### Scenario: Pairing without a known bot
- **WHEN** the bot's username is unknown (no `getMe` answer)
- **THEN** the code is returned without a link or QR code, and unpairing an unpaired bot reports false
