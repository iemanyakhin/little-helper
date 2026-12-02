# telegram-chat Specification

## Purpose
Chat with the assistant from Telegram: routing of «?» messages and chat mode, a thread per local day, streamed answers by message edits, approvals by inline buttons, errors and privacy.

## Requirements

### Requirement: Chat routing
An owner message starting with «?» SHALL go to the assistant instead of the Inbox, with the prefix removed. `/chat on` (or `/chat`) SHALL turn chat mode on and `/chat off` SHALL turn it off; the mode SHALL be stored in `lh.db` and survive restarts. In chat mode every plain owner message SHALL go to the assistant, and `/capture <text>` SHALL still capture to the Inbox. With chat mode off, plain messages SHALL be captured as before.

#### Scenario: Chat mode toggle
- **GIVEN** the owner is paired
- **WHEN** they send `/chat on`, then «как дела у проекта», then `/capture купить хлеб`, `/chat off`, «позвонить Олегу»
- **THEN** the first text reaches the model and is answered, the Inbox holds exactly «купить хлеб» and «позвонить Олегу», and no model call happens after `/chat off`

#### Scenario: Question prefix
- **WHEN** chat mode is off and the owner sends «? что у меня завтра»
- **THEN** the model receives «что у меня завтра», the answer arrives as a reply to that message, and the Inbox stays empty

### Requirement: Day thread
Telegram chat messages SHALL go to one thread per local day (date computed by code in `time.tz`), titled «Чат в Телеграме, <date>» (in `ui.language`), created on first use; later messages that day SHALL continue the same thread with its history.

#### Scenario: Same thread for the day
- **WHEN** the owner asks two questions on the same day
- **THEN** one thread exists and the second model call carries the first question in its history

### Requirement: Streamed answer
The answer SHALL appear in one Telegram message that is edited while the model writes, with at most one send or edit per second for that answer. Text SHALL be sent as MarkdownV2 that keeps code, bold and headings and escapes every other special character, falling back to plain text when Telegram rejects the markup. An answer longer than 4096 UTF-16 units SHALL continue in further messages, each within the limit.

#### Scenario: Streaming edits throttle
- **WHEN** the model streams an answer over three seconds
- **THEN** the message is sent once and edited, consecutive sends/edits are at least a second apart, and the last edit holds the whole answer

#### Scenario: Long reply split
- **WHEN** the answer has about 11 000 characters
- **THEN** it arrives as at least three messages, each at most 4096 UTF-16 units

### Requirement: Approvals from buttons
A tool approval requested during a Telegram turn SHALL be sent as a message with the inline buttons «Разрешить», «Отклонить», «Разрешить в этой ветке» that resolve it as `allow`, `deny` or `allow_thread`. Button presses SHALL be accepted only from the owner's chat and user; others SHALL be ignored. When the approval is resolved (in Telegram or in the app) the message SHALL show the decision and lose its buttons; a press on a request that is no longer pending SHALL be answered as stale.

#### Scenario: Approval via callback
- **GIVEN** a Telegram turn waits for approval of `note_write`
- **WHEN** a press of «Разрешить» arrives from another chat, then from the owner chat by another user, then from the owner
- **THEN** only the owner's press runs the tool, the message ends with «✓ Разрешено», and a later «Отклонить» on the next request returns «denied by the user» to the model and shows «✗ Отклонено»

### Requirement: Chat errors
When no model is configured, the model fails, a turn limit is hit, or the answer is stopped (`/stop`), the owner SHALL get a short message in `ui.language` naming the case (for model failures, only the error class).

#### Scenario: Model unavailable
- **WHEN** the model call fails with a network error
- **THEN** the owner gets «Модель сейчас недоступна (network), ответа нет. Попробуйте позже.»; without `default_model` the reply says the assistant has no model; with `ui.language: en` the texts are English

### Requirement: Chat privacy
Telegram chat SHALL use the agent loop with the app's rules (private memory facts only for local models, module state, approvals). Message and answer texts SHALL NOT be written to the log at any level.

#### Scenario: No texts in the log
- **WHEN** the owner chats through Telegram
- **THEN** the lhd log has neither the question nor the answer
