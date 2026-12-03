## 1. Encoder

- [x] 1.1 `lh_voice::ogg_opus::encode` (feature `opus`): 16 kHz mono → Ogg/Opus (RFC 7845 headers, pre-skip, end trimming), libopus via `opus` 0.4 + `ogg` 0.9; no ffmpeg
- [x] 1.2 Tests: `round_trip_through_the_decoder`, `empty_is_refused`

## 2. Daemon

- [x] 2.1 Bot API: `message.voice`, `getFile`, file download (20 MB cap, memory only), multipart `sendVoice`, `editMessageReplyMarkup`, `sendChatAction record_voice`
- [x] 2.2 Voice in: recognize with `Voice::transcribe`, intent «вопрос»/«?» → assistant, chat mode → assistant, else capture «… (голос)» with reference `voice:<id>`; error replies (model missing, too long, bad audio, empty)
- [x] 2.3 `Speaker::render_voice`: paragraphs → WAV in a private temp folder → 16 kHz, no playback; fake engine writes a real WAV
- [x] 2.4 «Ответить голосом» under assistant answers, `/brief` and the morning brief; button texts kept in memory (64); quiet hours → `disable_notification`; text fallback
- [x] 2.5 Bot texts `telegram.voice_*`, `/help`, non-text reply
- [x] 2.6 Tests (`tests/it/telegram_voice.rs`, mock Bot API): `voice_message_becomes_a_capture` (incl. no audio kept), `dictated_question_and_voice_reply` (button → `sendVoice` with OGG), `chat_mode_takes_voice`, `foreign_voice_is_ignored`, `brief_by_voice_in_quiet_hours`, `no_voice_no_button_and_model_hint`; unit `intents`, `voice_mark_goes_on_the_first_line`

## 3. Desktop bug found on the way

- [x] 3.1 Settings: the open section lives in `#/settings/<section>`; Vitest + WebKit e2e `settings-nav.spec.ts`

## 4. Checks

- [x] 4.1 `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `openspec validate --all --strict`, UI vitest/eslint/tsc

## 5. Live checks (user, after `lh service update`; speech model downloaded: Settings → «Голос»)

- [ ] 5.1 Send the bot a voice note «Купить молоко завтра» → reply «Во «Входящих»: Купить молоко завтра (срок: …) (голос)»; the item is in «Входящие» in the app
- [ ] 5.2 Voice note «Вопрос, что у меня завтра?» → the assistant answers in text; under the answer there is «🔊 Ответить голосом»
- [ ] 5.3 Press «🔊 Ответить голосом» → a voice note in the chat with the Milena/Yuri voice (Settings → «Голос»), nothing plays on the Mac
- [ ] 5.4 `/brief` → the button under the brief → the brief as a voice note; after 21:00 it arrives without a sound
- [ ] 5.5 `/chat on`, any voice note → the assistant answers; `/chat off`
- [ ] 5.6 Forward a voice note from another person to the bot from a second account (not the owner) → no answer
- [ ] 5.7 `ls -la $TMPDIR | grep lh-voice` and the data folder: no `.ogg`/`.wav` left
