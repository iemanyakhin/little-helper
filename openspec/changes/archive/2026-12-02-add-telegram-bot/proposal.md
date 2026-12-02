## Why

Phase 3 (docs/plans/phase-3.md, B3 and B7) promises capture from the phone through a Telegram bot ("from Telegram < 2 s to the Inbox", concept scenario 9) and the morning brief in Telegram. B3 (`add-tasks-capture`) reserved the source channel `telegram` and B7 (`add-daily-brief`) left a `BriefChannel` stub that always fails. The bot token is now in the secret store (account `telegram`). Concept: Telegram is the cheapest mobile channel (§7, Ф7a), the bot answers only the owner's chat, messages are untrusted data, and `lhd` uses long polling (no webhooks: the daemon listens on loopback only).

## What Changes

- **Long polling in `lhd`**: a background loop calls `getUpdates` with the offset stored in `lh.db` (migration `0009_telegram.sql`, `telegram_state`), so a restart neither loses nor repeats updates. It runs only while `telegram.enabled` (new setting, default off) is on and a token exists; errors back off exponentially (1 s → 60 s); SIGTERM stops it at once (the pending long poll is dropped).
- **Pairing**: `lh telegram pair` asks the daemon for a one-time code (8 characters, 10 minutes, 5 wrong tries) and turns `telegram.enabled` on; the first `/start <code>` from a chat binds that chat as the owner (stored in `lh.db`). Updates from any other chat are dropped and logged without their content.
- **Owner messages**: plain text goes to the Inbox (source `telegram`, reference = message id) without a model call, and the bot replies «Во «Входящих»: … (срок: …)» right away; with the productivity module off the item is kept as a note and the reply says so. Commands: `/inbox` (open items), `/brief` (today's brief, built if none), `/help`. Other message kinds get a short "text only" reply.
- **Brief delivery**: a real Telegram `BriefChannel` (`sendMessage` to the owner, MarkdownV2 with every special character escaped, split at line breaks under Telegram's 4096-character limit, plain-text retry when Telegram rejects the markup). The morning brief is sent when `nudges.channels` has `telegram` (concept §5.15 "Каналы"), unchanged from B7.
- **Daemon API**: `GET /v1/telegram` (enabled, token, bot from `getMe`, owner, polling state), `POST /v1/telegram/pair`, `DELETE /v1/telegram/owner`, `POST /v1/telegram/test`.
- **CLI**: `lh telegram status|pair|unpair|test`.
- **Privacy**: message texts are never logged; the token never appears in logs or errors (request URLs are stripped from HTTP errors).

Out of scope: free-form chat with the agent from Telegram (later: a thread per chat with approvals as inline buttons), voice and photo capture, reminders other than the brief, group chats, webhooks, a Telegram module in the module registry (the switch is `telegram.enabled` until the registry gets non-productivity modules).

## Capabilities

### New Capabilities
- `telegram-bot`: polling, pairing, owner-only access, capture, commands, brief delivery, status API, privacy.
- `cli-telegram`: `lh telegram`.

### Modified Capabilities
None (the delivery rule of `daily-brief` is in the open change `add-daily-brief`; the Telegram sender is described here).

## Impact

`lhd`: new `telegram.rs` (Bot API client, poller, handlers, brief channel), `telegram_api.rs`, `store/telegram.rs`, migration 9; `Options` gains `telegram` (API base, secret store) and `run_telegram`, the brief test hook becomes `brief_telegram`; `main.rs` turns polling on; `settings.rs` gains `telegram.enabled`; `Daemon::shutdown` stops the poller. `lh-proto`: `telegram` module. `lh-client`: telegram calls. `lh-cli`: `telegram.rs`. No new dependencies.
