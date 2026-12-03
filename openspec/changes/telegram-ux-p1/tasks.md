## 1. Bot

- [x] 1.1 `BotApi::set_commands`, `bot_commands`; called when polling starts (best effort)
- [x] 1.2 Greeting `telegram.greeting` after pairing
- [x] 1.3 `looks_like_question`, `question_keyboard`; capture reply with the button; callback `q:` removes the item and starts the chat
- [x] 1.4 Approval button «Разрешать сегодня» / «✓ Разрешено на сегодня»
- [x] 1.5 `action_done` → «✓ …» with «Отменить» (`u:`), callback runs `Threads::undo`
- [x] 1.6 Tests: `telegram_chat.rs` `command_menu_and_greeting`, `a_question_captured_by_mistake`, `done_actions_with_undo`, `approval_via_callback`; unit `question_detection_and_buttons`, `bot_command_menu`, `approval_buttons`

## 2. Checks

- [x] 2.1 fmt, clippy, tests, `openspec validate --all --strict`
- [ ] 2.2 Live check by the user after `lh service update`: «/» shows the menu; «что у меня завтра» → «Это вопрос — ответить»; «? запиши мысль …» → «✓ … · Отменить»
