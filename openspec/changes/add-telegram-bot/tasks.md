# Tasks

## 1. Storage, settings and wire types

- [x] 1.1 Migration `0009_telegram.sql` (`telegram_state`); `store/telegram.rs` offset and owner reads and writes
- [x] 1.2 Setting `telegram.enabled` (default false)
- [x] 1.3 `lh-proto::telegram`: `TelegramStatus`, `TelegramBot`, `TelegramOwner`, `TelegramPairing`, `TelegramSent`

## 2. Bot

- [x] 2.1 `lhd::telegram`: Bot API client (`getMe`, `getUpdates`, `sendMessage`; URLs stripped from errors), backoff, pairing codes, MarkdownV2 escaping and splitting, reply texts
- [x] 2.2 Unit tests: `markdown_v2_escapes_every_special_character`, `split_keeps_lines_and_limit`, `backoff_doubles_and_caps`, `pairing_code_alphabet_and_tries`, `capture_reply_texts`; store: `offset_and_owner_round_trip`
- [x] 2.3 Poller (offset, owner-only, pairing, capture, `/inbox`, `/brief`, `/help`), `TelegramChannel` for briefs, `Options::with_telegram`, stop on `Daemon::shutdown`
- [x] 2.4 Routes in `telegram_api.rs`; `lh-client` calls
- [x] 2.5 Tests with a mock Bot API (`crates/lhd/tests/telegram.rs`): `offset_survives_a_restart`, `off_without_the_setting_or_the_token`, `stops_on_shutdown`, `growing_delays`, `pair_with_a_code`, `wrong_code`, `foreign_chat_ignored`, `capture_reply_in_time`, `module_off_keeps_a_note`, `inbox_and_brief_commands`, `brief_sent_and_split`, `not_paired`, `status_before_pairing`

## 3. CLI

- [x] 3.1 `lh telegram status|pair [--no-wait]|unpair|test`
- [x] 3.2 Tests (`crates/lh-cli/tests/telegram.rs`): `status_and_pairing`, `test_without_an_owner`

## 4. Checks

- [x] 4.1 `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `openspec validate --all --strict`
- [ ] 4.2 Live check (with the user; real data dir; `scripts/build-dev.sh && target/debug/lh service restart`):
  1. `lh telegram status` → `@little_helper_13_bot`, `not paired`. The first read of the `telegram` secret by `lhd` shows a Keychain dialog (the item was stored by `lh`): «Always Allow» once. 2026-12-02 06:10 UTC: the agent's first `lh telegram status` opened that dialog and timed out after 30 s (left for the user).
  2. `lh telegram pair` → open the printed `t.me/…?start=…` link on the phone and press Start (or send `/start <code>`); the command prints «Paired with …».
  3. In the bot: «купить подарок маме до пятницы» → the reply «Во «Входящих»: … (срок: …)» within 2 s; `lh inbox list` shows it with source `telegram`.
  4. Send a message to the bot from another Telegram account → no reply, nothing in `lh inbox list`.
  5. `/inbox` → the item; `/brief` → today's brief (module on); `/help`.
  6. `lh settings set nudges.channels "[app, telegram]"`, `lh brief --now` → the brief arrives in Telegram; `lh telegram test` → a test message.
  7. `grep -c "купить подарок" ~/Library/Logs/Little\ Helper/lhd*.log` → 0 for every file; `grep telegram ~/Library/Logs/Little\ Helper/lhd.log` shows only "polling started", "paired", "foreign chat ignored" lines without texts or the token.

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 4.2 steps 1, 2, 3 and the `lh telegram test` part of 6 passed with the user on 2026-12-02 (bot status, pairing, capture from the bot); open: step 1 again after `lh service update`, 4 (foreign account ignored), 5 (`/inbox`, `/brief`, `/help`), 6 (scheduled brief arrives in Telegram with the calendar), 7 (no texts or token in logs); bot avatar via @BotFather.
