## ADDED Requirements

### Requirement: Voice messages from the owner
A voice note from the owner's chat SHALL be downloaded into memory (at most 20 MB and `voice_input.max_seconds`), recognized by the daemon's recognizer (routing class `stt`) and handled like a text message: captured with reference `voice:<message id>` and the reply «Во «Входящих»: <text>[ (срок: <date>)] (голос)», or sent to the assistant in chat mode or when the text starts with «вопрос» or «?» (without that word). Voice notes from other chats SHALL NOT be downloaded, recognized or answered.

#### Scenario: Voice message becomes a capture
- **GIVEN** chat 1001 is the owner and the model is downloaded
- **WHEN** it sends a voice note recognized as «Купить молоко завтра»
- **THEN** the Inbox has «Купить молоко завтра» with source `telegram`/`voice:…`, and the reply starts «Во «Входящих»: Купить молоко завтра (срок:» and ends « (голос)»

#### Scenario: A dictated question goes to the assistant
- **WHEN** the owner's voice note is recognized as «Вопрос, что у меня завтра?»
- **THEN** the assistant is asked «что у меня завтра?» and nothing is captured

#### Scenario: Chat mode takes voice
- **GIVEN** chat mode is on
- **WHEN** the owner sends a voice note
- **THEN** its text goes to the assistant

#### Scenario: Voice from a foreign chat is ignored
- **WHEN** chat 2002 sends a voice note
- **THEN** no `getFile` call and no download happen, the recognizer is not called, and 2002 gets no message

### Requirement: Voice recognition problems are explained
Without a downloaded speech model the reply SHALL say where to download it; an empty recognition SHALL ask to repeat; a note longer than `voice_input.max_seconds` SHALL be refused with the limit. Nothing SHALL be captured in these cases.

#### Scenario: Model not downloaded
- **WHEN** the owner sends a voice note and the speech model is missing
- **THEN** the reply names Settings → «Голос» and nothing is captured

### Requirement: Telegram voice audio is not kept
The voice note SHALL exist only in memory until it is recognized; no file of it SHALL be written, and the recognized text SHALL NOT be logged.

#### Scenario: No copy of the recording
- **WHEN** a voice note was captured
- **THEN** no file in the daemon's home holds the recording's bytes or has an audio extension

### Requirement: Reply by voice
Assistant answers and briefs sent to Telegram SHALL carry a button «Ответить голосом» when a voice and an Ogg/Opus encoder are available. A press from the owner's chat SHALL render the text with the reading voices and rate (`speech:`) without playing it on the computer, encode it as Ogg/Opus and send it with `sendVoice` as a reply to the pressed message. A failure SHALL be answered with text.

#### Scenario: Voice reply to an answer
- **WHEN** the assistant answered and the owner presses «Ответить голосом» under it
- **THEN** `sendVoice` uploads an `audio/ogg` file with an `OpusHead` as a reply to that message, its length matches the rendered paragraphs, and nothing plays on the computer

#### Scenario: Brief by voice
- **WHEN** the owner sends `/brief` and presses the button under it
- **THEN** a voice note is sent

### Requirement: Stale or foreign voice buttons
A press on a voice button whose text is no longer kept SHALL get a short notice and no voice; a press from another chat SHALL be ignored.

#### Scenario: Stale button
- **WHEN** the owner presses a voice button whose text is gone
- **THEN** the button answers «уже не озвучить» and no voice is sent

#### Scenario: Foreign press
- **WHEN** chat 2002 presses a voice button
- **THEN** no voice is sent

### Requirement: No voice button without a voice
The button SHALL NOT be shown when no voice can speak or the build has no encoder.

#### Scenario: No voice, no button
- **GIVEN** no voice can speak
- **WHEN** a brief is sent
- **THEN** it has no voice button

### Requirement: Voice follows the quiet hours
Voice SHALL only be sent in answer to a press. A voice reply finished inside the quiet hours (`nudges.quiet_hours`, local time) SHALL be sent with `disable_notification`. Reminders and nudges SHALL stay text with their own rules.

#### Scenario: Quiet hours make it silent
- **GIVEN** quiet hours 21:00–09:00 and the local time 22:30
- **WHEN** the owner presses «Ответить голосом» under a brief
- **THEN** the `sendVoice` request has `disable_notification: true`; at 12:00 it has none
