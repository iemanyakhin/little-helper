## Why

The Telegram bot (`add-telegram-bot`) only captures to the Inbox and answers `/inbox`, `/brief`, `/help`. On the phone the user also wants to ask the assistant something and approve its actions without opening the Mac app (concept §5.15, Ф3 «Telegram как самый дешёвый мобильный канал»).

## What Changes

- **Chat routing**: an owner message starting with «?» (or «？») goes to the assistant once; `/chat on|off` (`/chat` alone = on) switches chat mode, stored in `lh.db` (`telegram_state.chat_mode`), in which every plain message goes to the assistant. `/capture <text>` captures in either mode. Unpairing resets the mode.
- **One thread per local day**: «Чат в Телеграме, YYYY-MM-DD» (date computed by code in `time.tz`), created on first use; the app shows it like any thread.
- **Streaming**: the answer streams into one Telegram message edited at most once a second; MarkdownV2 that Telegram always accepts (code, bold, headings kept, everything else escaped; plain-text retry on a markup error); split into more messages past 4096 UTF-16 units (a code block cut by a split is closed and reopened).
- **Approvals**: each approval request arrives as a message with an inline keyboard «Разрешить / Отклонить / Разрешить в этой ветке» wired to `Threads::approve`; presses (`callback_query`) count only from the owner's chat and user; a decision made in the app or in Telegram updates the message.
- **Errors**: no model configured, model unavailable (by error class), turn limit, stop (`/stop`) → localized replies (`ui.language`).
- **Privacy**: unchanged rules — the turn is the normal agent loop (private facts only reach local models); no message or answer text in logs at any level.

Out of scope (noted in the help and design): composer features in Telegram (`/now`, `/remember`, `/project`, tool hints, `@` references; `/brief` and `/capture` keep their bot meaning), voice and photos, group chats, choosing the model from Telegram.

## Capabilities

### New Capabilities
- `telegram-chat`: chat mode and «?», the day thread, streamed answers, approvals from buttons, errors, privacy.

### Modified Capabilities
None (`telegram-bot` is still the open change `add-telegram-bot`; its help text and `allowed_updates` grow here).

## Impact

`lhd`: `telegram/chat.rs` (routing, streaming, approvals), `telegram.rs` (Bot API `send` with keyboards, `edit`, `answerCallbackQuery`, `sendChatAction`; `callback_query` updates; `/chat`, `/stop`, `/capture`), `store/telegram.rs` (chat mode and thread keys, no migration), `lib.rs` (`Telegram::set_threads`). `lh-core` i18n: `telegram.chat_*`, `telegram.approv*`. Tests: `crates/lhd/tests/telegram_chat.rs`, mock Bot API grows `editMessageText`, `answerCallbackQuery`, `sendChatAction`. No new dependencies.
