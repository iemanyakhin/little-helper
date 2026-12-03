## Context

A2 decodes Ogg/Opus in pure Rust (`symphonia-opus`) and recognizes in memory; A1 renders text with `say`/espeak-ng/Piper into WAV and plays it. Telegram voice notes are Ogg/Opus both ways. ffmpeg is not part of macOS (ADR 0009 left the encoder open).

## Decisions

1. **Encoder: libopus through the `opus` crate, Ogg pages by the `ogg` crate, no ffmpeg.** `opus` 0.4 builds libopus from source with CMake (`opusic-sys`, static), which the build already needs for whisper.cpp; the FFI stays in that crate, our code keeps `unsafe_code = "forbid"`. Pure-Rust Opus encoders are not production quality. The Ogg/Opus stream follows RFC 7845: `OpusHead` (pre-skip = encoder lookahead × 3), `OpusTags`, 20 ms mono frames at 16 kHz, 24 kbit/s VoIP; the last granule position trims the padding. A round-trip test decodes it with our own decoder. Feature `opus` (default on) can be turned off; the button then disappears and the reply stays text.
2. **Rendering for Telegram does not use the player.** `Speaker::render_voice` reuses the reading's text preparation, voices and rate, renders paragraph WAVs into a private temp folder, decodes them to 16 kHz with `lh_voice::audio::decode`, joins them with 300 ms pauses and deletes the folder. It does not touch a reading in progress and never plays on the Mac. At most 15 minutes.
3. **Button texts are kept in memory** (last 64, `vo:<n>` in `callback_data`, which is limited to 64 bytes). After a restart a press answers «уже не озвучить — попросите ещё раз». Persisting answer texts for a button is not worth a table.
4. **Audio stays in memory.** The download is read chunk by chunk with a 20 MB cap, moved into `Voice::transcribe` and dropped there (the A2 path). The test scans the daemon's home for the recording's bytes.
5. **Intent by the first word.** «?» (as for text) or «вопрос»/«question» followed by a non-letter asks the assistant once («вопросы к Олегу» stays a capture). Chat mode sends everything to the assistant. Dates in captures go through the same capture path as text.
6. **Quiet hours.** Voice is never pushed: only a press sends it. A press inside `nudges.quiet_hours` still gets its answer but with `disable_notification`, so a long render finished after the phone was put away does not ring. Reminders, nudges and the morning brief keep their own rules and stay text.
7. **Which recognizer model.** Telegram uses `voice_input.model` like the app (ADR 0009 suggested `medium-q5_0` on the Pro when downloaded; that is the user's «Точнее» setting, not an automatic switch).

## Risks

- Live Telegram voice notes (48 kHz Opus from phones) are only tested through our decoder on synthetic notes; the user's check in tasks §5 covers real ones.
- A long answer takes seconds to render with `say`; the «record_voice» action shows progress, but there is no cancel.
