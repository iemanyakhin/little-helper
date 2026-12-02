## Context

`lhd` long-polls the Bot API (`add-telegram-bot`) and owns the agent loop (`Threads`: one runner per thread, live broadcast of committed events and text deltas, pending approvals as oneshot channels resolved by `Threads::approve`). Telegram reaches `lhd` only through the poller; there is no inbound HTTP.

## Decisions

1. **Routing.** Owner text → command? → `?`-prefix → chat mode → capture. Commands keep their meaning in chat mode; `/capture <text>` is the way to capture while chat mode is on. A bare «?» gets a hint. Chat mode is a key in `telegram_state` (no migration), so it survives restarts; unpairing deletes it (a new owner starts with captures).

2. **Thread per local day, not one «Telegram» thread.** A single endless thread grows the history sent with every model call and keeps «Разрешить в этой ветке» grants forever. A day thread bounds both, and in the app the day's conversation is easy to find. Date = `TimeCtx::now().date()` (code, `time.tz`); the `(date, thread id)` pair is stored in `telegram_state.chat_thread`; a deleted thread is replaced. Title from i18n («Чат в Телеграме, 2026-12-02» / «Telegram, …»). The thread uses `default_model` (or the model set on the thread in the app).

3. **Streaming.** The handler subscribes to the runner's live channel before posting, finds its turn by `turn_started.user_seq`, accumulates deltas and committed `assistant_message`s (joined by a blank line), and flushes when the text changed and at least `EDIT_INTERVAL` (1 s) passed since the last send/edit — the final flush waits for the interval too, so the whole answer is ≤ 1 edit/s. Each flush splits the text into parts (≤ 4096 UTF-16 units of the converted text; bounded by the fully escaped length, minus room for a reopened fence), edits the parts that changed and sends new ones. A message that joins a running turn (steering) gets no separate answer: the running answer shows it. On a lagged broadcast the committed text is rebuilt from the journal. The poller does not wait for answers (each runs in its own task), so captures and button presses are served meanwhile.

4. **MarkdownV2.** Model Markdown is converted, not passed through: fenced code (only `` ` `` and `\` escaped), inline code and `**bold**` closed on the same line, `#` headings → bold; everything else is escaped. A part that ends inside a code block closes it and the next part reopens it. If Telegram still rejects the markup, the part is sent/edited as plain text.

5. **Approvals.** On `approval_requested` of its turn the handler flushes the text so far and sends a plain-text message «Разрешить «tool»?» + the tool's `details` (or the arguments, cut at 1000 characters) with an inline keyboard. Button data is `ap:<n>:<a|d|t>` where `n` maps (in memory) to `(thread, call id, message)`: call ids may exceed Telegram's 64-byte limit. `callback_query` is accepted only when both the message's chat and the presser are the owner; others are logged (ids only) and ignored without an answer. A press calls `Threads::approve`; the toast says the decision; on `approval_resolved` (from Telegram or the app) the message is edited to show the decision and the keyboard disappears. A press on a resolved/unknown request answers «Запрос уже неактуален» and removes the keyboard. After a daemon restart the map is empty — like pending approvals themselves.

6. **Errors.** Posting fails without a model → «Ассистенту не задана модель…»; `turn_failed` → «Модель сейчас недоступна ({class})…» (class only, never the provider message), `limit` → its own text; `turn_stopped` (`/stop`) → «Ответ остановлен.»; an answer with no text → «Ассистент ничего не ответил.». Texts follow `ui.language`.

7. **Privacy.** The turn is the normal agent loop, so memory privacy (private facts only to local models), module state (tools offered per module) and approval rules are those of the app. Logs carry chat, message, update and thread ids and error classes only. Answers travel through Telegram like the brief does.

8. **Ownership.** `Telegram` holds `Weak<Threads>`: threads reach the bot through tools (reminders → `TelegramChannel`), and a strong reference would keep the daemon (and the memory store lock) alive after `Daemon` is dropped.

## Risks / Trade-offs

- An answer from a local model may mention a private fact and then travel through Telegram's servers; same exposure as the brief. Later: a per-channel privacy switch.
- Edits are best effort: a failed edit is logged and the next flush retries with the full text.
- Approval buttons are lost on restart (the turn is gone too).
