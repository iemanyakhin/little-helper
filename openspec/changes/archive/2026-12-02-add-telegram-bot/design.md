## Context

B3 and B7 of phase 3. The Inbox capture path (`Inbox::capture`) is local and model-free (< 100 ms); B7's `Briefs::generate` sends to a `BriefChannel` when `nudges.channels` has `telegram`. The bot token lives in the OS secret store under account `telegram` (`lh secret set telegram`); only `lhd` reads it. The daemon listens on loopback only, so Telegram can't push to it: it must poll.

## Goals / Non-Goals

Goals: owner-only bot, capture from the phone in under 2 s, the brief in Telegram, a safe pairing flow without typing chat ids, restart-safe offsets, no content or token in logs.

Non-goals: chat with the agent, media capture, webhooks, several owners, group chats.

## Decisions

1. **Long polling from `lhd`.** `getUpdates?offset=&timeout=25&allowed_updates=["message"]`; HTTP timeout = poll timeout + 10 s. One loop, started by `Options::with_telegram` (set in `main`; tests start it against a mock server). Each turn of the loop reads `telegram.enabled` (settings are live) and the token (cached; re-read after 60 s when missing, and after a 401). While off or without a token the loop waits for a settings change or 30 s. The loop exits on a cancellation token that `Daemon::shutdown` triggers (main calls it after SIGTERM); the in-flight long poll is dropped, which is safe because the offset is only advanced for handled updates.

2. **Offset in `lh.db`.** `telegram_state(key, value)` holds `offset`, `owner_chat_id`, `owner_name`, `paired_at`. After each update is handled the offset becomes `update_id + 1` and is stored before the next update (at-least-once: a crash between handling and storing repeats one update, which is better than losing a capture). A restart resumes from the stored offset.

3. **Backoff.** Network errors, 5xx, 409 (another poller or a webhook) and 429 (`retry_after` honored) wait `min(base · 2^(n-1), max)` with base 1 s and max 60 s; a success resets n. 401/404 (bad token) drop the cached token and wait the max. Base and max are options so tests use milliseconds.

4. **Pairing.** `POST /v1/telegram/pair` makes a code of 8 characters from an unambiguous alphabet (`ring` RNG), valid 10 minutes, kept in memory (a restart cancels it), and turns `telegram.enabled` on through the normal settings patch (written to `settings.yaml`, `settings_changed` event). It refuses while an owner is set (409). The first `/start <code>` (also what the deep link `t.me/<bot>?start=<code>` sends) from a private chat with the right code binds that chat; a wrong code counts against 5 tries, after which the code is void. A wrong or expired code gets a short reply (the person typing `/start <code>` is most likely the owner); any other message from a chat that is not the owner gets no reply. `DELETE /v1/telegram/owner` unpairs; `telegram.enabled` stays as it is.

5. **Owner-only.** Every update whose `chat.id` is not the stored owner is dropped (pairing aside) and logged at info as `telegram: update from a foreign chat ignored` with the chat id and update id only. Message text is never logged at any level; errors name the update id.

6. **Capture.** Owner text (or a caption) → `Inbox::capture{channel: "telegram", reference: message_id}`; the reply goes out right after the insert, as plain text (no parse mode: user text is never interpreted as markup), replying to the message. Reply: «Во «Входящих»: <first line, at most 80 characters>» plus « (срок: <display>)» for a resolved date or « (срок уточню при разборе)» for an ambiguous one. With the productivity module off: «Сохранено как заметка: … Модуль «Продуктивность» выключен — включите его, чтобы разбирать входящие (lh module enable productivity).» No model is called on this path.

7. **Commands.** `/help` and `/start` (paired) → the help text. `/inbox` → up to 20 open items, oldest first, with their suggested date; «…и ещё N». `/brief` → the newest brief of today, else a new one built with trigger `telegram` without channel delivery (the reply is the delivery); with the module off, a hint. `/brief` runs in its own task so a slow model does not hold up captures. Unknown commands get the help. Messages without text (photos, voice, stickers) → «Пока я принимаю только текст.»

8. **Brief channel.** `TelegramChannel` implements `BriefChannel`: it fails with a reason when `telegram.enabled` is off, the token is missing or nobody is paired. The text goes out as MarkdownV2: the first line bold, every character of `_*[]()~\`>#+-=|{}.!\\` escaped. Chunks are cut at line breaks (a longer line at character boundaries) so that each escaped chunk has at most 4096 UTF-16 units; when Telegram answers 400 "can't parse entities" the chunk is resent without a parse mode. The channel used is `nudges.channels` (concept §5.15) rather than a new `modules.productivity.brief_channels`, to keep one place for "where reminders go".

9. **Token hygiene.** The token appears only in request URLs; every `reqwest::Error` is stripped with `without_url()` before it becomes a message; Telegram's `description` is safe to show.

10. **Status.** `GET /v1/telegram` calls `getMe` live (10 s timeout) to show the bot's username and whether the token works; it returns the owner (chat id, name, paired time), whether a pairing code is pending, whether the poller runs, and the last poll error.

## Risks / Trade-offs

- At-least-once handling can duplicate a capture after a crash in a ~1 ms window. Acceptable.
- The pairing code travels through Telegram in clear text; it is short-lived, single-use and limited to 5 tries.
- A token stored after the daemon started is noticed within 60 s (or on the next 401).
- A Telegram module in the registry (concept §5.13 "Модули") is left for later; until then `telegram.enabled` is the switch and `lh telegram pair` turns it on.
