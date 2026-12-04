## ADDED Requirements

### Requirement: Hands-free dictation ends on silence
A hands-free recording SHALL end by itself after 1.5 s of quiet that follows at least 240 ms of speech, or after 8 s without speech; short pauses inside speech SHALL not end it; a steady loud room SHALL not count as speech. Speech is a frame whose RMS is above 0.012 and above 2.5× the noise floor measured on the first frames. The app SHALL apply the same rules (`lh_voice::vad` is the reference).

#### Scenario: Hands-free recording stops after the speech
- **WHEN** 0.6 s of room noise, 1.2 s of speech and then quiet come in
- **THEN** the endpointer ends the recording about 1.5 s after the speech; with only noise and a click it ends as no speech after 8 s

### Requirement: Silence around speech is trimmed before recognition
The daemon SHALL cut leading and trailing silence (keeping 250 ms around the speech) before recognition and SHALL answer empty text without running the recognizer when the recording holds no speech; a recording that is speech throughout SHALL be kept whole.

#### Scenario: Silence around speech is trimmed before recognition
- **WHEN** a recording has 2 s of quiet, 1 s of speech and 3 s of quiet
- **THEN** about 1.5 s are recognized; quiet only gives empty text

### Requirement: Dictated text can be sent at once
The setting `voice_input.auto_send` (default off; desktop key «Отправлять сразу») SHALL make the app send dictated text right away in the chat composer and the quick-ask window instead of leaving it in the field.

#### Scenario: Auto send sends the dictated text
- **WHEN** «Отправлять сразу» is on and a dictation ends
- **THEN** the text is sent as a message without pressing «Отправить»
