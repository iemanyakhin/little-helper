## Why

UX research (`docs/design/ux-research-2026-12.md` §7, T1, T5, T6; backlog P1-7): the «?» prefix is hard to discover, so a question sent to the bot silently lands in the Inbox; there is no command menu (`setMyCommands` is never called); the greeting after pairing lists commands without an example; the approval button «Разрешить в этой ветке» uses the git word «ветка» although the Telegram conversation is one day. With change undoable-actions the bot also needs the «Сделано · Отменить» line.

## What Changes

- The bot sets its command menu (`setMyCommands`: chat, capture, inbox, brief, stop, help, in the interface language) when polling starts.
- After pairing the bot greets with what it does and an example «? что у меня завтра».
- A captured text that looks like a question (ends with «?» or starts with a question word) gets the button «Это вопрос — ответить»: a press removes the item from the Inbox and asks the assistant (data `q:<item id>`).
- Approval buttons: «Разрешить», «Отклонить», «Разрешать сегодня» (still `allow_thread`: the Telegram thread is the day).
- Each `action_done` of a Telegram turn is sent as «✓ <summary>» with the button «Отменить» while it can be undone (data `u:<undo id>`); a press undoes it and the message becomes «↩ Отменено: <summary>»; a failed undo is answered with the human error text.

## Capabilities

### Modified Capabilities
- `telegram-bot`: command menu, greeting, question button on captures.
- `telegram-chat`: approval button label, done lines with undo.

## Impact

`crates/lhd/src/telegram.rs`, `crates/lhd/src/telegram/chat.rs`, texts in `crates/lh-core` (`telegram.*`), tests with the Bot API mock.
