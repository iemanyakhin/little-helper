## 1. Engine (`crates/lh-voice`)

- [x] 1.1 Decoding to 16 kHz mono: symphonia (WAV, Ogg, WebM/MKV, MP4, CAF, AIFF; PCM, ADPCM, FLAC, Vorbis, AAC) + `symphonia-opus`; resampling; length limit; fixtures `tests/fixtures/privet.{wav,ogg,webm,m4a}`
- [x] 1.2 `Transcriber` trait, `Language` (auto/ru/en), `clean_text`, silence gate
- [x] 1.3 whisper.cpp engine (`whisper-rs` 0.16, Metal + flash attention on macOS), ru/en detection, prompt; real-model tests with `LH_TEST_WHISPER_MODEL` and `say -v Milena`/`Samantha`
- [x] 1.4 Model catalog `small`/`medium-q5_0` with size and SHA-256

## 2. Daemon

- [x] 2.1 `voice.rs`: model status, download with progress and SHA-256, warm-up, idle unload, vocabulary from people and projects, in-memory decoding
- [x] 2.2 `POST /v1/stt`, `GET|POST /v1/stt/model` (`voice_api.rs`), body limit 64 MB, feature `voice_input`
- [x] 2.3 Routing class `stt` (`decide_stt`, `classes.stt`, `local-only`), decisions in `GET /v1/routing`
- [x] 2.4 Settings `voice_input:` with validation
- [x] 2.5 Error codes `stt_model_missing`, `stt_unavailable`, `bad_audio` with human texts (lh-core, UI catalog regenerated)
- [x] 2.6 Tests `crates/lhd/tests/it/voice.rs`: recording_before_the_model_is_downloaded, model_download_with_progress_and_checksum, corrupted_download_is_discarded, recognize_an_uploaded_recording, webm_ogg_and_mp4_recordings_are_accepted, unreadable_or_too_long_recordings_are_refused, audio_is_not_kept, dictated_dates_go_through_the_normal_capture_path, names_of_people_and_projects_help_recognition, local_only_project_never_sends_voice_to_the_cloud, the_model_is_unloaded_when_idle; routing unit test stt_is_local_by_default_and_local_only_refuses_cloud

## 3. CLI

- [x] 3.1 `lh listen --file … [--language] [--project] [--capture] [--download] [--json]`, client methods (`lh-client/src/voice.rs`)
- [x] 3.2 Tests `crates/lh-cli/tests/it/listen.rs`: transcribe_a_file_from_the_cli, listen_capture_suggests_the_date, listen_without_model_names_the_download_command, real_whisper_transcribes_say_milena (with `LH_TEST_WHISPER_MODEL`)

## 4. Desktop (Tauri)

- [x] 4.1 Commands `stt_transcribe` (base64), `stt_model_status`, `stt_model_download`; capability entries
- [x] 4.2 `Info.plist` with `NSMicrophoneUsageDescription`; permission handler (microphone Allow, camera Deny); `scripts/entitlements/lh-desktop.plist` (`audio-input`) used by `scripts/build-dmg.sh`
- [x] 4.3 Test `voice_input_before_the_model_is_downloaded` (tests/commands.rs)

## 5. Desktop UI

- [x] 5.1 `lib/voice.ts`: MediaRecorder recorder with level meter, WAV conversion in the webview (fallback: original blob), `insertDictation`, push-to-talk chord
- [x] 5.2 `components/lh/voice-input.tsx`: mic button, recording panel (meter, time, «Отменить»), setup dialog (model download with progress → microphone explanation), errors
- [x] 5.3 Composer (button in the bar next to «Отправить») and «Записать мысль…» in the Inbox
- [x] 5.4 Fake recorder and `stt_*` in `testing/fake-tauri.ts`
- [x] 5.5 Vitest `pages/voice-input.test.tsx` (dictate_into_the_composer, cancel_a_recording, push_to_talk, escape_cancels_push_to_talk, first_recording_downloads_the_model_and_explains_the_prompt, not_now_never_opens_the_microphone, microphone_denied_says_where_to_allow_it, nothing_heard_keeps_the_field, dictate_a_thought_into_the_inbox) and `lib/voice.test.ts`
- [x] 5.6 Playwright `e2e/voice.spec.ts`, both themes, axe on the setup dialog, the recording panel and the Inbox

## 6. Docs

- [x] 6.1 `docs/plans/audio.md`: A2 status; ADR 0009 stays «предложено» until the user's live check

## 7. Checks

- [x] 7.1 fmt, clippy `-D warnings`, `cargo test --workspace`, `openspec validate --all --strict`, UI lint/typecheck/vitest/playwright

## 8. Live checks for the user (microphone; not run by agents)

- [ ] 8.1 Update the service when convenient: `lh service update` (one Keychain approval), then `lh listen --download` (≈488 МБ into `~/Library/Caches/Little Helper/stt/`; on the Pro, `lh settings set voice_input.model medium-q5_0` and `lh listen --download` for «Точнее»).
- [ ] 8.2 CLI on a real voice: `say` is not enough — record a note in QuickTime («Новая аудиозапись», export .m4a) or Voice Memos, then `lh listen --file ~/Desktop/note.m4a` and `lh listen --capture --file …` with a date («в пятницу после обеда»). Expect the text in ≈1–2 s and a suggested date.
- [ ] 8.3 App: rebuild the preview app (`scripts/build-dev.sh`, then `cargo build -p lh-desktop` and copy to `~/Applications/LittleHelperPreview/lh-desktop`, or `scripts/build-dmg.sh`). Click the microphone in the chat: the explanation appears first, then the macOS prompt «Little Helper хочет получить доступ к микрофону» — allow. Speak, «Готово: распознать»: the text appears in the field and is not sent.
- [ ] 8.4 Hold ⌥Space in the composer, speak, release; press Esc while holding — nothing is inserted. Watch the level meter move with your voice.
- [ ] 8.5 «Входящие» → microphone in «Записать мысль…» → dictate «позвонить маме в субботу» → Enter: the item has the suggested date.
- [ ] 8.6 Refuse the permission once (System Settings → Privacy & Security → Microphone → off): the app says where to allow it. Turn it back on.
- [ ] 8.7 After ≈1 min idle `lh listen` status shows the model unloaded (Activity Monitor: `lhd` memory drops by ≈0.7 GB).
- [ ] 8.8 Report the real WER impression (ADR 0009 «Проверка на живом голосе»): if dates or names are lost often, switch the Pro to `medium-q5_0`.
