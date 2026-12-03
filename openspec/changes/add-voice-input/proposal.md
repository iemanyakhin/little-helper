## Why

Stage A2 of `docs/plans/audio.md`: dictate instead of typing — in the chat composer and in «Записать мысль…» — with recognition on the Mac (ADR 0009: whisper.cpp `small`, local by default). Spike A0 chose the engine; nothing in the product could record or recognize speech yet.

## What Changes

- New crate `lh-voice`: decoding of WAV, WebM/Ogg (Opus, pure-Rust `symphonia-opus`), MP4/M4A (AAC), CAF, AIFF, FLAC to 16 kHz mono; `Transcriber` trait; whisper.cpp engine through `whisper-rs` (Metal + flash attention on macOS, CPU on Linux; feature `whisper`, needs CMake) with ru/en detection, a vocabulary prompt and a silence gate.
- Daemon: `POST /v1/stt` (raw body, `Content-Type` as a hint, `language`, `workspace`) → text + language; `GET|POST /v1/stt/model` — model status and download with progress and SHA-256 into `<cache>/stt/`; warm-up after download; unload after `voice_input.unload_after_seconds` idle. Audio is decoded in memory and never written to disk.
- Routing: media class `stt` (`classes.stt` in `policy.yaml`, default `local/whisper`); privacy of `local-only` projects; cloud recognizers are refused until A4. Decisions appear in `GET /v1/routing`.
- Settings `voice_input:` (`model`, `language`, `max_seconds`, `unload_after_seconds`).
- CLI: `lh listen --file x.wav [--language] [--project] [--capture] [--download] [--json]`.
- Desktop: microphone button in the composer and in «Записать мысль…», push-to-talk (hold ⌥Space in the field), level meter and «Отменить», setup dialog (model download, then the explanation of the macOS prompt before it shows). Tauri: commands `stt_transcribe`, `stt_model_status`, `stt_model_download`; `NSMicrophoneUsageDescription` (`Info.plist`), webview permission handler (microphone allowed after the app's explanation, camera denied), `com.apple.security.device.audio-input` entitlement in the dmg build. Text goes into the field; the user sends it.
- Feature group `voice_input` in `/v1/health`; error codes `stt_model_missing`, `stt_unavailable`, `bad_audio` with human texts.

## Capabilities

### New Capabilities
- `voice-input`: speech recognition API, model download, routing class `stt`, audio privacy, CLI and desktop dictation.

## Impact

`crates/lh-voice` (new), `crates/lhd` (`voice.rs`, `voice_api.rs`, `routing.rs`, `settings.rs`), `crates/lh-proto` (`voice.rs`, compat), `crates/lh-client` (`voice.rs`), `crates/lh-cli` (`listen.rs`), `crates/lh-core` (errors, catalog), `apps/desktop` (Tauri commands, `Info.plist`, UI `components/lh/voice-input.tsx`, `lib/voice.ts`), `scripts/build-dmg.sh`, CI needs CMake (present on GitHub runners). Build time: whisper.cpp C++ adds ~1–3 min to a clean build.
