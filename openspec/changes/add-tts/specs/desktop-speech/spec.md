## ADDED Requirements

### Requirement: Speak button
Every finished assistant answer SHALL have «Озвучить». While that answer is read, the button SHALL turn into pause/resume, stop and a progress bar (`role=progressbar`, «абзац N из M»); when the reading ends or stops it SHALL be «Озвучить» again. The app SHALL reach the speaker only through the `speech_status`, `speech_speak`, `speech_control` and `speech_voices` commands.

#### Scenario: Speak button with pause, resume, stop and progress
- **WHEN** the user presses «Озвучить» under an answer with two paragraphs and a code block, then «Пауза», «Продолжить» and «Остановить озвучивание»
- **THEN** `speech_speak` got the answer with its message source, the controls show «абзац 1 из 2», the fake speaker goes paused, playing, idle, and «Озвучить» is back

#### Scenario: Reading ends by itself
- **WHEN** a short reading plays to the end
- **THEN** progress reaches 1 and «Озвучить» is back

### Requirement: Reading outside an answer and stopping
A reading no answer on screen owns (`/say <text>`, the `speak` tool, the Settings sample) SHALL show the same controls in a bar above the composer. Sending a message SHALL stop the reading. Errors (no voice, nothing to read) SHALL be shown as a toast with the human text.

#### Scenario: A new message stops reading in the app
- **WHEN** an answer is being read and the user sends a message
- **THEN** the speaker is idle and the answer shows «Озвучить»

#### Scenario: No voice shows the reason
- **WHEN** the machine has no voice and the user presses «Озвучить»
- **THEN** a toast says «На этом компьютере нет голоса для озвучивания» and nothing is read

### Requirement: Voice settings
Settings SHALL have a «Голос» section with a Russian voice list («Автоматически» first), an English voice list («Системный по умолчанию» first), the rate (80-400 words per minute) and «Прослушать», plus how to install more macOS voices. Without a voice the section SHALL show the «нет голоса» message and disable the lists and «Прослушать».

#### Scenario: Voices, rate and a sample
- **WHEN** the user opens Settings → «Голос», picks «Yuri (Enhanced)», sets the rate to 220, presses «Прослушать» and picks «Автоматически» again
- **THEN** the lists show only Russian or English voices, `speech.voice` becomes `Yuri (Enhanced)` and then null, `speech.rate` 220, and a sample is read with source `settings`

#### Scenario: No voice on Linux in Settings
- **WHEN** the machine has no voice
- **THEN** the section shows «нет голоса: …» as an alert and «Прослушать» is disabled
