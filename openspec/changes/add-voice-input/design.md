## Context

ADR 0009 (spike A0): whisper.cpp `small` + initial prompt + flash attention keeps 22/22 dates on synthesized Russian, ~0.7 s per 3 s phrase on M4, 0.75 GB RAM. Recording happens in WKWebView (Tauri); the webview reaches the daemon only through Tauri commands.

## Decisions

1. **Decoding in Rust, not ffmpeg.** symphonia 0.6 covers WAV/Ogg/WebM/MP4 containers and AAC/Vorbis/FLAC/PCM; Opus comes from `symphonia-opus` (pure Rust, `forbid(unsafe_code)`, RFC 6716 conformance tests). No external tool is needed, and the same path serves Telegram voice notes (Ogg/Opus) in A3. Resampling is a box low-pass plus linear interpolation — enough for Whisper, whose front end works below 8 kHz.
2. **The webview converts to 16 kHz WAV when it can** (`decodeAudioData` + `OfflineAudioContext`); if WebKit cannot decode its own recording, the original MediaRecorder blob is sent and the daemon decodes it. Either way the upload is one request with a raw body (base64 only across the Tauri IPC).
3. **Audio never touches the disk.** The body is decoded in memory inside a blocking task that owns the bytes; they are dropped when it ends. The plan allowed a temp file; memory only is stricter and simpler. Test `audio_is_not_kept` scans the whole home for the recording's bytes after success and failure.
4. **Routing class `stt` is separate from chat classes.** Its chain holds recognizers (`local/whisper`, later cloud ones), it never falls back to chat classes, and a `local-only` project rejects non-local entries. Cloud recognizers are listed as unavailable until A4, so a policy that names only a cloud recognizer refuses with `stt_unavailable` instead of silently going local.
5. **Model management in the daemon.** `small` (default) and `medium-q5_0` with sizes and SHA-256 compiled in; download to `<cache>/stt/<file>.part`, hash while streaming, rename on success, delete on any failure. Readiness is "file exists with the exact size" (hash checked once at download). After a download the model is loaded and run once on silence (Metal compiles shaders on the first run, ~45 s). The model is unloaded after `unload_after_seconds` idle (default 60) to spare RAM on the 8 GB Air.
6. **Language**: `auto` detects with `whisper_lang_auto_detect` and picks the likelier of ru/en (other languages are out of scope); explicit `ru`/`en` skip detection.
7. **Silence gate**: RMS below 0.003 returns empty text instead of Whisper's hallucinations («Продолжение следует…»); bracketed non-speech marks are stripped.
8. **Vocabulary prompt**: fixed product terms + names of people and projects (local data, local engine), capped at 600 characters.
9. **Dates are not special-cased.** The text goes into the field; the user sends it and the usual capture/chat path runs the temporal engine. `lh listen --capture` uses the same `POST /v1/inbox` with `source.ref = "voice"`.
10. **Desktop permission flow**: the app shows its own explanation (stored as `lh.voice.explained`) before the first `getUserMedia`; Tauri's permission handler answers WebKit's media request with Allow for the microphone (so WebKit adds no second prompt) and Deny for the camera; macOS then shows its TCC prompt with `NSMicrophoneUsageDescription`. A refusal shows where to enable it in System Settings.
11. **Push-to-talk is in-app** (hold ⌥Space in the focused field; Esc cancels), not a global shortcut — a global hotkey would need the microphone while the app is in the background, which the plan avoids.

## Risks

- Live speech is harder than synthesized Milena (ADR 0009): real WER is unknown until the user's checks (tasks §8).
- WKWebView MediaRecorder formats vary by macOS version; both conversion paths exist but the real webview was not exercised tonight (no microphone).
- whisper.cpp adds a C++/CMake build; on CI it adds minutes.
