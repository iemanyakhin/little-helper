## ADDED Requirements

### Requirement: Speech recognition API
The daemon SHALL recognize speech in an uploaded recording at `POST /v1/stt` (raw body; WAV, WebM, Ogg, MP4/M4A, CAF, AIFF or FLAC; `Content-Type` as a hint) and answer the text, the language (`ru` or `en`; `auto` detects between them), the duration, the recognizer and the routing decision. A recording that cannot be read SHALL be refused with `bad_audio` (422, or 413 when longer than `voice_input.max_seconds`). Silence SHALL give empty text.

#### Scenario: Recognize an uploaded recording
- **WHEN** a 2 s WAV at 48 kHz is posted to `/v1/stt?language=auto` with the model downloaded
- **THEN** the answer has the text, `language: ru`, `duration_ms: 2000`, `engine: local/whisper`, the recognizer got 16 kHz samples, and `GET /v1/routing` lists the `stt` decision

#### Scenario: WebM, Ogg and MP4 recordings are accepted
- **WHEN** Opus in WebM and Ogg and AAC in M4A are posted (also with `application/octet-stream`)
- **THEN** each is decoded and recognized

#### Scenario: Unreadable or too long recordings are refused
- **WHEN** garbage, an empty body or a recording longer than `voice_input.max_seconds` is posted
- **THEN** the daemon answers `bad_audio` (422, 422, 413) and the recognizer is not called

### Requirement: Speech model download
The daemon SHALL offer the whisper.cpp models of ADR 0009 (`small` by default, `medium-q5_0`), download the configured one on `POST /v1/stt/model` into `<cache>/stt/` with progress in `GET /v1/stt/model` (`missing`, `downloading`, `ready`, `failed`), check its SHA-256, and discard a partial or corrupted file. Recognition before the download SHALL answer `stt_model_missing` (409). The model SHALL be unloaded from memory after `voice_input.unload_after_seconds` idle.

#### Scenario: Recording before the model is downloaded
- **WHEN** a recording is posted and the model file is missing
- **THEN** the answer is 409 `stt_model_missing` and the status is `missing`

#### Scenario: Model download with progress and a checksum
- **WHEN** the download is started (twice)
- **THEN** one download runs, the status shows intermediate progress and ends `ready` with only the model file in `<cache>/stt/`

#### Scenario: A corrupted download is discarded
- **WHEN** the downloaded bytes do not match the SHA-256
- **THEN** the status is `failed` with the reason, no file is left, and recognition still answers `stt_model_missing`

#### Scenario: The model is unloaded when idle
- **WHEN** `unload_after_seconds` is 1 and a recording was recognized
- **THEN** the status reports the model loaded, then not loaded within seconds

### Requirement: Speech recognition is routed as class stt
Speech recognition SHALL be routed as the media class `stt`: the `classes.stt` chain of `policy.yaml`, else `local/whisper`. A `local-only` project SHALL never use a non-local recognizer; cloud recognizers SHALL be refused until a cloud stage adds them. When nothing may be used the daemon SHALL answer `stt_unavailable` (409) with the reasons.

#### Scenario: A local-only project never sends voice to the cloud
- **WHEN** the policy lists only a cloud recognizer and a recording for a `local-only` project is posted, then the chain also lists `local/whisper`
- **THEN** the first answer is `stt_unavailable` naming local-only, the second is recognized by `local/whisper` with a `privacy` step

### Requirement: Audio is not kept
The daemon SHALL NOT write uploaded audio to disk; it SHALL be decoded in memory and dropped when the request ends, after success and after failure.

#### Scenario: Audio is not kept
- **WHEN** a recording is recognized and a truncated one fails
- **THEN** no file under the Little Helper home holds the recording's bytes

### Requirement: Dictated text goes through the normal paths
Recognized text SHALL be returned to the client, which puts it into the field; dates in it SHALL be handled when the user sends it, by the usual capture or chat path. Names of people and projects SHALL be given to the recognizer as vocabulary.

#### Scenario: Dictated dates go through the normal capture path
- **WHEN** «Позвонить Ивану послезавтра в десять утра» is recognized on Tuesday 2026-12-01 and captured with `source.ref: voice`
- **THEN** the Inbox item suggests 2026-12-03

#### Scenario: Names of people and projects help recognition
- **WHEN** a person «Елена Кузнецова» and a project «Ремонт дачи» exist
- **THEN** the recognizer's prompt contains the product terms and both names

### Requirement: Transcribe a file from the CLI
`lh listen --file <recording>` SHALL print the recognized text (language and timing on stderr); `--json` prints the result, `--language` and `--project` are passed on, `--capture` sends the text to the Inbox like `lh capture` (with the suggested date), and `--download` downloads the model with progress first. Without the model the error SHALL name `lh listen --download`.

#### Scenario: Transcribe a file from the CLI
- **WHEN** `lh listen --file note.wav` runs with the model present, then with `--language en --json`, then with `--capture`
- **THEN** the text is printed, the JSON has `language: en` and `engine: local/whisper`, and the capture prints «Сохранено во «Входящие»» with the suggested date and stores `source.ref: voice`

### Requirement: Dictation in the app
The chat composer and «Записать мысль…» SHALL have a microphone button and push-to-talk (hold ⌥Space in the field; Esc cancels). While recording the app SHALL show a level meter, the time and «Отменить». The recognized text SHALL be inserted at the caret; the app SHALL NOT send it.

#### Scenario: Dictate into the composer
- **WHEN** the user types «Напомни:», clicks the microphone, sees the level move and clicks «Готово: распознать»
- **THEN** `stt_transcribe` got the WAV and the field reads «Напомни: Позвонить Ивану послезавтра в 10»; nothing was sent

#### Scenario: Cancel a recording
- **WHEN** the user clicks «Отменить» while recording
- **THEN** the recording is dropped and nothing is recognized

#### Scenario: Push to talk
- **WHEN** the user holds ⌥Space in the composer and releases it (or presses Esc while holding)
- **THEN** the text is inserted (or nothing is recognized)

#### Scenario: Dictate a thought into the Inbox
- **WHEN** the user dictates in «Записать мысль…» and presses Enter
- **THEN** the field holds the text first and `inbox_capture` gets it only on Enter

### Requirement: Microphone permission explained first
Before the first recording the app SHALL offer the speech model download with progress and then explain the macOS microphone prompt; the microphone SHALL NOT be opened before the user continues. A refused permission SHALL say where to allow it.

#### Scenario: First recording downloads the model and explains the prompt
- **WHEN** the model is missing and the explanation was never shown, and the user clicks the microphone, downloads the model and continues (or chooses «Не сейчас»)
- **THEN** a progress bar shows the download, «macOS спросит доступ к микрофону» follows, and the microphone opens only after «Продолжить»

#### Scenario: Microphone denied
- **WHEN** macOS refuses the microphone
- **THEN** the app says to allow it in «Конфиденциальность и безопасность → Микрофон»
