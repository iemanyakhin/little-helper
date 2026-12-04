## 1. Natural voices (daemon)

- [x] 1.1 Spike: Piper's macOS build fails (`libespeak-ng.1.dylib` missing); sherpa-onnx 2.x has no espeak frontend; sherpa-onnx 1.13.8 `sherpa-onnx-offline-tts` runs `ru_RU-irina-medium` on M4 (RTF 0.06 at 4 threads)
- [x] 1.2 `speech::piper`: catalog with sizes and SHA-256 (engine for macOS arm64/x64, Linux x64/arm64; espeak-ng data; 6 voices), download with progress and hash, selective extraction, staging swap, `.sha256` markers, warm-up, render command (length scale, threads, text last)
- [x] 1.3 `LocalEngine` (Piper + system, system player), `lh_platform::speech::{player, voice_rank}`
- [x] 1.4 Routing class `tts` (`decide_tts`, `local/piper` → `local/system`, cloud refused until A4); default voice per language by quality; deleted Piper voice falls back
- [x] 1.5 API `GET /v1/speech/voices` (catalog, `engine_bytes`, defaults, `engine`), `POST /v1/speech/voices/download`, feature `neural_voices`; `lh say --voices` shows Piper ids
- [x] 1.6 First sentence split off; first-audio latency logged
- [x] 1.7 Tests: `catalog_offers_russian_and_english_with_checksums`, `only_needed_entries_are_extracted`, `render_command_passes_voice_rate_and_text_last`, `default_voice_prefers_piper_then_premium_then_enhanced`, `voice_reply_renders_with_the_piper_voice`, `tts_prefers_piper_then_system_and_refuses_cloud`, `first_sentence_is_split_off`, `download_a_natural_voice_and_read_with_it`, `corrupted_voice_download_is_discarded`; live `LH_TEST_PIPER_LIVE=1 … live_download_and_render`

## 2. VAD and recognition

- [x] 2.1 `lh_voice::vad` (endpointer, frame levels, trim) with tests `stops_after_silence_that_follows_speech`, `short_pauses_inside_speech_do_not_stop`, `no_speech_and_clicks_end_as_no_speech`, `loud_room_raises_the_bar`, `max_length_wins`, `trim_keeps_speech_with_a_margin`
- [x] 2.2 `/v1/stt` trims silence; no speech → empty text without the recognizer
- [x] 2.3 Setting `voice_input.auto_send`

## 3. Desktop

- [x] 3.1 `VoiceInput`: tap = hands-free with VAD (`lib/vad.ts`), second tap stops; ⌥Space registry (focused → page main → app-wide Inbox panel; hidden pages skipped), tap vs hold (400 ms); inline model offer; explanation only before the first prompt (Permissions API); auto send
- [x] 3.2 Composer and quick ask: `onSend`; «Записать мысль…» saves dictation at once with «Отменить»; app-wide panel
- [x] 3.3 Settings → «Голос»: natural voices (download, progress, sample, choose), «Автоматически: …», auto send, note on macOS voices; Tauri `speech_voice_download`, key `voice_input.auto_send`
- [x] 3.4 Fake bridge: Piper catalog and downloads, `thenSilence` recorder, `voiceAutoSend`
- [x] 3.5 Vitest: `vad.test.ts`, `voice-input.test.tsx`, `speech.test.tsx`, `quick-ask.test.tsx`; Playwright `voice.spec.ts`, `speech.spec.ts` (both themes, axe)

## 4. Docs

- [x] 4.1 ADR 0009 amendment (Piper via sherpa-onnx, latency, VAD), `docs/plans/audio.md`

## 5. Measurements (MacBook Pro M4, 2026-12-04)

- [x] 5.1 Render to first audio: Piper irina ~0.8 s for a 75-char phrase (process start + model load ~0.5 s), 1.7 s for 335 chars; `say` Milena 0.95 s / 1.05 s; first start of a fresh download 1.7 s (warm-up covers it)

## 6. Live checks (user, after `lh service update`)

- [ ] 6.1 Settings → «Голос» → «Ирина» «Скачать», «Прослушать»: natural enough? Compare Денис/Дмитрий/Руслан
- [ ] 6.2 «Озвучить» under an answer: Ирина reads, the first sound comes quickly; Telegram «Ответить голосом» uses Ирина
- [ ] 6.3 Microphone: one tap, speak, pause → text in the field without a second tap; ⌥Space from anywhere in the app and in quick ask; «Записать мысль…» saves at once with «Отменить»
- [ ] 6.4 A noisy room: the recording still ends (or a second tap ends it)
