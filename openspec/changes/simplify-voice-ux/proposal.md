## Why

Live testing on 2026-12-04 (user feedback): «звучание хочется более естественного» — the only Russian voice macOS ships, compact Milena, sounds robotic; and «много нажатий для работы с микрофоном, надо упростить». Mapped flow before this change (add-voice-input):

| Path | Clicks from idle to text in the field |
|---|---|
| First time | mic → dialog «Нужна модель» → «Скачать модель» → wait → «Продолжить» (explanation) → macOS «Разрешить» → speak → «Готово: распознать» — **5 clicks** + the system prompt |
| Every time | mic → speak → «Готово: распознать» — **2 clicks** (+ Enter to send; in «Записать мысль…» + «Сохранить») |
| ⌥Space | only while the field has focus, held for the whole phrase |

## What Changes

- **Natural voices.** Piper neural voices (MIT; `ru_RU-irina/denis/dmitri/ruslan-medium`, `en_US-amy/lessac-medium`) run by sherpa-onnx's `sherpa-onnx-offline-tts` helper, downloaded on demand into `<cache>/tts/piper/` with SHA-256 pinned in code (engine ~20 MB + espeak-ng data ~7 MB once, ~67 MB per voice). A downloaded voice reads by default; the system voices stay (macOS Enhanced/Premium voices are preferred automatically). Settings → «Голос»: «Естественные голоса» with «Скачать» (progress), «Прослушать» (sample with that voice), «Выбрать». Same text preparation; Telegram «Ответить голосом» renders with the chosen engine. The first sentence of a reading renders on its own to cut first-audio latency.
- **Routing class `tts`** (`classes.tts`, default `local/piper` → `local/system`): picks the engine when no voice is chosen; cloud synthesizers are refused as "not available yet" until A4; `local-only` projects never use one.
- API: `GET /v1/speech/voices` adds `catalog`, `engine_bytes`, `default_voice(_en)`, `voices[].engine`; `POST /v1/speech/voices/download {voice}`; feature `neural_voices`. Tauri command `speech_voice_download`. `lh say --voices` prints the id of Piper voices.
- **One action for the microphone.** Tap starts; the recording stops by itself after 1.5 s of quiet that follows speech (energy VAD; `lh_voice::vad` is the reference, `ui/src/lib/vad.ts` runs it live) or on a second tap. ⌥Space works anywhere in the window and in the quick-ask window: a tap is hands-free, holding records until release; with no dictation field on the page it records a thought for the Inbox. The model download is offered inline at the microphone (no dialog) and the recording starts when it is ready; the explanation shows only before the very first macOS prompt (never once the microphone is allowed). «Записать мысль…» dictated into the empty field saves at once with «Отменить». Optional `voice_input.auto_send` («Отправлять сразу»). The daemon trims silence around speech before Whisper.

After: first time **2 clicks** (mic, «Скачать модель») + «Продолжить» once + the system prompt; every time **1 tap** (or ⌥Space) and speak.

## Capabilities

### Modified Capabilities
- `speech`: natural voices, routing class `tts`, voice choice by quality, first-sentence split.
- `voice-input`: hands-free dictation with VAD, silence trimming, `voice_input.auto_send`.
- `desktop-speech`: natural voices in Settings; the simpler microphone flow in the app and the quick-ask window.

## Impact

`crates/lh-voice` (`vad.rs`), `crates/lhd` (`speech/piper.rs`, `speech.rs`, `speech/text.rs`, `routing.rs`, `voice.rs`, `settings.rs`, `speech_api.rs`; deps `tar`, `bzip2` with its pure-Rust backend), `crates/lh-platform` (`player`, `voice_rank`), `crates/lh-proto` (speech types, feature), `crates/lh-cli` (`say --voices`), `apps/desktop` (command, setting key, UI). ADR 0009 amended. No new build tools; the helper is downloaded at run time, so CI never fetches it.
