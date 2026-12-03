## Why

Stage A3 of `docs/plans/audio.md`: the owner talks to the bot by voice. UX research (T7) found «Пока я принимаю только текст» as the bot's answer to voice notes; A2 (`add-voice-input`) gave the daemon a local recognizer and A1 (`add-tts`) a reading voice, so both directions are now possible without the cloud.

## What Changes

- Voice notes from the owner's chat are downloaded into memory (`getFile` + file URL, at most 20 MB and `voice_input.max_seconds`), recognized by the daemon's recognizer (routing class `stt`, local whisper.cpp by default) and handled like text: captured to the Inbox with the reply «Во «Входящих»: … (голос)» (reference `voice:<message id>`), or sent to the assistant in chat mode or when the words start with «вопрос» / «?». Audio never reaches the disk; the text is never logged. Voice from any other chat is not downloaded.
- «🔊 Ответить голосом» under assistant answers (`editMessageReplyMarkup` on the last part) and under the brief (`/brief` and the morning brief). A press renders the text with the reading voices into WAV in a private temp folder (`Speaker::render_voice`, nothing plays on the Mac), encodes Ogg/Opus in memory (`lh_voice::ogg_opus`, libopus via the `opus` crate + `ogg`, feature `opus`) and sends it with multipart `sendVoice` as a reply. Without a voice or an encoder the button is not shown; a failure is answered with text.
- Voice is only sent in answer to a press; inside the quiet hours (`nudges.quiet_hours`) it goes with `disable_notification`. Reminders and nudges stay text with their rules.
- Bot texts: new `telegram.voice_*` messages; `/help` mentions voice; the non-text reply says text and voice are accepted.

## Capabilities

### New Capabilities
- `telegram-voice`: voice notes in, voice replies out, privacy and quiet hours.

### Modified Capabilities
- `telegram-bot`: «Capture from Telegram» — messages without text or voice get the reply that text and voice are accepted.

## Impact

`crates/lh-voice` (`ogg_opus.rs`, features `opus`), `crates/lhd` (`telegram/voice.rs`, `telegram.rs`, `telegram/chat.rs`, `speech.rs`, `lib.rs`; reqwest `multipart`; feature `opus` on by default), `crates/lh-core` (catalog), tests (`tests/it/telegram_voice.rs`, mock Bot API: `getFile`, file download, `sendVoice`, `editMessageReplyMarkup`). Build: libopus is compiled with CMake (already required by whisper.cpp). ADR 0009's open question «ffmpeg or a Rust encoder» is settled: no ffmpeg.
