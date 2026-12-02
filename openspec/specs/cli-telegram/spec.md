# cli-telegram Specification

## Purpose
The `lh telegram` commands: bot status, pairing with the owner's chat, unpairing and a test message.

## Requirements

### Requirement: Telegram from the command line
`lh telegram status` SHALL print whether Telegram is on, the bot's username (or why it is unknown), the owner or «not paired», and the poller state. `lh telegram pair` SHALL print the pairing code with the deep link and wait until the bot is paired (at most until the code expires; `--no-wait` returns at once). `lh telegram unpair` SHALL remove the owner. `lh telegram test` SHALL send a test message to the owner. A refused request SHALL exit with status 1 and print the error.

#### Scenario: Status and pairing
- **GIVEN** a token is stored and a mock Bot API answers `getMe` with `little_helper_test_bot`
- **WHEN** the user runs `lh telegram status`, then `lh telegram pair --no-wait`, the chat sends `/start <code>`, then `lh telegram status`, `lh telegram test` and `lh telegram unpair`
- **THEN** the first output has `@little_helper_test_bot` and `not paired`, the second has the code and `t.me/little_helper_test_bot?start=`, the third names the owner, the test message reaches the chat, and after unpair `status` says `not paired` again

#### Scenario: Test without an owner
- **WHEN** nobody is paired and the user runs `lh telegram test`
- **THEN** the exit status is 1 and the output says `lh telegram pair`
