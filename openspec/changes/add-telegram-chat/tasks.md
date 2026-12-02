# Tasks

## 1. Bot API and storage

- [x] 1.1 `BotApi::send` (keyboard, returns the message id), `edit`, `answer_callback`, `typing`; `callback_query` updates; `allowed_updates` += `callback_query`
- [x] 1.2 `telegram_state` keys `chat_mode`, `chat_thread`; unpair clears them (`chat_mode_and_thread_round_trip`)

## 2. Chat

- [x] 2.1 Routing: `?` prefix, `/chat on|off`, `/capture`, `/stop`; help text
- [x] 2.2 Day thread; streaming with ≤ 1 edit/s; MarkdownV2 conversion and split (`question_prefix`, `markdown_v2_safe_answers`, `long_answer_split` unit tests)
- [x] 2.3 Approvals as inline keyboards, owner-only callbacks, decision shown on resolve (`approval_buttons`)
- [x] 2.4 Localized errors (ru/en), no texts in logs
- [x] 2.5 Mock Bot API tests (`crates/lhd/tests/telegram_chat.rs`): `chat_mode_toggle` (also day thread title and log privacy), `question_prefix` (same thread for the day), `streaming_edits_throttle`, `approval_via_callback`, `long_reply_split`, `model_unavailable`

## 3. Checks

- [x] 3.1 `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `openspec validate --all --strict`
- [ ] 3.2 Live check (the user; needs `lh service update` to run the new `lhd`, and `default_model` set):
  1. In the bot: «? какой сегодня день недели» → a reply to your message that grows while it is written (edits ~1/s), ends with the answer.
  2. `/chat on` → «Режим чата включён…»; «что у меня завтра» → an answer, `lh inbox list` unchanged; `/capture купить хлеб` → «Во «Входящих»: купить хлеб»; `/chat off` → plain messages go to the Inbox again. Restart the service: the mode stays.
  3. «? добавь во входящие «позвонить Олегу»» → a message «Разрешить «inbox_add»?…» with three buttons; «Разрешить» → the item appears, the message ends with «✓ Разрешено». Repeat with «Отклонить» → nothing added, «✗ Отклонено».
  4. In the app the thread «Чат в Телеграме, <today>» holds the conversation; an approval asked in Telegram can also be answered in the app (the Telegram message updates).
  5. «? напиши подробный план на неделю, по шагам, с примерами кода» → a long answer split into several messages, code blocks formatted.
  6. `/stop` during a long answer → «Ответ остановлен.»
  7. `grep -c "какой сегодня день" ~/Library/Logs/Little\ Helper/lhd*.log` → 0.

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 3.2 all steps («?» question streamed, `/chat on|off`, approval buttons, day thread in the app, long answer split, `/stop`, no texts in logs).
