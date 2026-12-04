## ADDED Requirements

### Requirement: Natural voices in Settings
Settings → «Голос» SHALL list the downloadable natural voices with name, gender and language and, per state, «Скачать · N МБ», a progress bar, «Повторить» with the reason, or «Прослушать» (a sample read with that voice) and «Выбрать» / «Читает сейчас». The voice selects SHALL show what «Автоматически» reads now, and the note SHALL say that macOS Enhanced and Premium voices are picked up automatically. The app SHALL reach downloads only through `speech_voice_download`.

#### Scenario: Natural voice download, sample and choice
- **WHEN** the user downloads «Ирина», listens to it and chooses it after choosing Milena
- **THEN** a progress bar shows, the voice becomes «Читает сейчас» by default, the sample is read with `piper:ru_RU-irina-medium`, and `speech.voice` is set to Milena and then to the Piper voice; both themes pass axe

### Requirement: One action for the microphone
Tapping the microphone SHALL start recording at once when the model is ready and the macOS prompt was answered before; the recording SHALL end by itself after a pause or on a second tap. A missing model SHALL be offered inline at the microphone (no dialog), and the recording SHALL start when it is ready. The explanation of the macOS prompt SHALL show only before the very first prompt, never when the microphone is already allowed.

#### Scenario: First recording offers the model inline and explains the prompt once
- **WHEN** the model is missing and the user taps the microphone, downloads the model, continues the explanation, finishes, and taps again
- **THEN** no dialog shows for the model, the explanation shows once before recording, and the second tap records with nothing in between

#### Scenario: Explanation is skipped when the microphone is already allowed
- **WHEN** the Permissions API says the microphone is granted
- **THEN** the first tap records without the explanation and the flag is stored

#### Scenario: One tap dictation stops by itself after a pause
- **WHEN** the user taps once, speaks and falls silent
- **THEN** the text lands in the field without a second tap and nothing is sent

### Requirement: Option Space anywhere
⌥Space SHALL work anywhere in the main window and in the quick-ask window: a tap starts hands-free dictation, holding records until release. With no dictation field on the page it SHALL record a thought for the Inbox. Hidden pages SHALL not take it.

#### Scenario: Option Space works without focus and in the quick-ask window
- **WHEN** ⌥Space is tapped with no field focused (then tapped again), held in the quick-ask field, or held on a page without a field
- **THEN** the composer gets the text, the quick-ask field gets it, and a thought is saved to the Inbox with «Отменить»

### Requirement: Dictated thoughts are saved at once
Dictated into the empty «Записать мысль…» field, the thought SHALL be saved at once with «Отменить»; dictated into a field with text, the words SHALL join that text.

#### Scenario: Dictate a thought into the Inbox
- **WHEN** the user dictates into the empty «Записать мысль…» field, then presses «Отменить»
- **THEN** the thought is saved at once and deleted; dictated into a field with text, the words join that text instead
