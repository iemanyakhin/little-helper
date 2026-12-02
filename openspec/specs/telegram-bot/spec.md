# telegram-bot Specification

## Purpose
The Telegram bot run by the daemon: long polling with backoff, pairing with the owner only, capture from messages, bot commands, brief delivery and the status and test API.

## Requirements

### Requirement: Long polling
The daemon SHALL receive Telegram updates by long polling `getUpdates` (no webhooks) only while `telegram.enabled` is true and the secret `telegram` exists. The offset SHALL be stored in `lh.db` after each handled update, so a restarted daemon continues after the last handled update. The loop SHALL stop when the daemon shuts down.

#### Scenario: Offset survives a restart
- **GIVEN** the owner is paired and the daemon has handled update 7
- **WHEN** the daemon is stopped and opened again on the same data directory
- **THEN** its first `getUpdates` asks for offset 8 and update 7 is not captured twice

#### Scenario: Off without the setting or the token
- **WHEN** `telegram.enabled` is false, or it is true and no token is stored
- **THEN** no request reaches the Bot API; after `telegram.enabled` is set to true with a token, polling starts without a restart

#### Scenario: Stops on shutdown
- **WHEN** the daemon shuts down during a long poll
- **THEN** the poller stops within a second

### Requirement: Backoff on errors
A failed `getUpdates` (network error, 5xx, 409, 429) SHALL be retried after a delay that doubles from the base (1 s) up to the maximum (60 s) and resets after a success; 429 SHALL wait at least `retry_after`.

#### Scenario: Growing delays
- **WHEN** the Bot API fails 3 times and then succeeds
- **THEN** the gaps between the requests grow (base, 2×base, 4×base) and the update after the failures is handled

### Requirement: Pairing
`POST /v1/telegram/pair` SHALL return a one-time code valid for 10 minutes and set `telegram.enabled` to true; it SHALL be refused with 409 while an owner is paired. The first `/start <code>` with that code SHALL bind its chat as the owner (stored in `lh.db`) and be answered with a confirmation; the code SHALL then be void. A wrong or expired code SHALL be answered with a hint and not pair; after 5 wrong codes the code SHALL be void. `DELETE /v1/telegram/owner` SHALL unpair.

#### Scenario: Pair with a code
- **WHEN** `POST /v1/telegram/pair` returns a code and chat 1001 sends `/start <code>`
- **THEN** `GET /v1/telegram` shows owner chat 1001, the chat gets a confirmation, `settings.yaml` has `telegram.enabled: true`, and a second `/start <code>` from chat 2002 does not change the owner

#### Scenario: Wrong code
- **WHEN** chat 1001 sends `/start WRONG123` while a code is pending
- **THEN** nobody is paired and the chat gets a reply that the code did not match

### Requirement: Owner only
Updates from any chat other than the paired owner (pairing aside) SHALL be ignored: nothing is stored, nothing is replied, and the log line has the chat id and update id but not the message text.

#### Scenario: Foreign chat ignored
- **GIVEN** chat 1001 is the owner
- **WHEN** chat 2002 sends «секретный текст»
- **THEN** the Inbox is unchanged, no message is sent to 2002, and the log has no «секретный текст»

### Requirement: Capture from Telegram
A text message (or a caption) from the owner SHALL be stored in the Inbox without a model call, with source channel `telegram` and reference = the message id, and SHALL be answered within 2 seconds with «Во «Входящих»: <text>» followed by « (срок: <date>)» when the rules found a date. With the productivity module off the item SHALL still be stored and the reply SHALL say it was kept as a note and how to turn the module on. Messages without text SHALL get a reply that only text is accepted.

#### Scenario: Capture reply in time
- **GIVEN** chat 1001 is the owner and the productivity module is on
- **WHEN** it sends «купить подарок маме до пятницы» as message 55
- **THEN** the Inbox has that text with source `telegram`/`55`, and within 2 seconds of the update the chat gets a reply starting «Во «Входящих»: купить подарок маме до пятницы (срок:»

#### Scenario: Module off keeps a note
- **WHEN** the module is off and the owner sends «позвонить Олегу»
- **THEN** the item is stored and the reply has «заметка» and `lh module enable productivity`

### Requirement: Bot commands
`/help` SHALL list the commands; `/inbox` SHALL list up to 20 open Inbox items oldest first and say how many more there are; `/brief` SHALL build a new brief for today and send it, so it reflects the calendar and the lists at the moment of asking rather than at the morning brief (with the module off, a hint instead). Unknown commands SHALL get the help.

#### Scenario: Inbox and brief commands
- **GIVEN** the owner captured two items and the module is on
- **WHEN** the owner sends `/inbox`, then `/brief`, then `/help`
- **THEN** the first reply lists both texts, the second starts with «Сводка на», the third names `/inbox` and `/brief`

#### Scenario: Brief command builds a new brief
- **GIVEN** a brief for today is already stored
- **WHEN** the owner sends `/brief`
- **THEN** a new brief with trigger `telegram` is stored and is today's newest

### Requirement: Brief delivery to Telegram
When `nudges.channels` has `telegram`, a brief SHALL be sent to the owner with `sendMessage` as MarkdownV2 with all special characters escaped, split at line breaks into messages of at most 4096 characters; it SHALL be recorded as failed with a reason when Telegram is off, has no token or no owner, or the API refuses.

#### Scenario: Brief sent and split
- **GIVEN** the owner is paired and `nudges.channels` is `[app, telegram]`
- **WHEN** a brief is built, and then a brief whose text is longer than 4096 characters is sent
- **THEN** the first arrives as one MarkdownV2 message whose special characters are escaped and its delivery is `delivered`; the long one arrives as several messages, each at most 4096 characters, cut at line breaks, together holding the whole text

#### Scenario: Not paired
- **WHEN** a brief is built with `telegram` in `nudges.channels` and no owner
- **THEN** the Telegram delivery is `failed` with a reason naming `lh telegram pair`

### Requirement: Telegram status and test API
`GET /v1/telegram` SHALL return whether it is enabled, whether a token is stored, the bot from `getMe` (or the error), the owner, whether a code is pending and the poller state. `POST /v1/telegram/test` SHALL send a test message to the owner and fail with 409 when nobody is paired. Neither the token nor message texts SHALL appear in responses or logs.

#### Scenario: Status before pairing
- **WHEN** a token is stored and nobody is paired
- **THEN** `GET /v1/telegram` has the bot's username from `getMe`, `paired: false`, and the token does not appear in the body
