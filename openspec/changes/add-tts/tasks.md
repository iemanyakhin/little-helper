## 1. Platform and text

- [x] 1.1 `lh-platform::speech`: probe, command lines (text on stdin), `say`/espeak-ng voice parsers, Russian/English filter, WAV duration, pause/resume signals
- [x] 1.2 `lhd::speech::text::prepare`: Markdown stripping, «ссылка», times, money, abbreviations, pronunciation, paragraph split, language
- [x] 1.3 Tests: `voices_listing_parser_say`, `voices_listing_parser_espeak`, `no_voice_on_linux`, `markdown_stripped_for_speech`, `times_money_and_abbreviations_spoken`, `long_paragraphs_split_at_sentences`

## 2. Daemon

- [x] 2.1 Speaker: paragraphs rendered ahead, temp folder removed, pause/resume/stop, progress, voice per language, first Russian voice by default
- [x] 2.2 `speech` settings with validation (`speech.rate` 80-400)
- [x] 2.3 API `/v1/speech*`, feature `speech`, errors `no_voice`/`nothing_to_say` with human texts
- [x] 2.4 Tool `speak` (read, only on explicit request); read batches see the latest user message
- [x] 2.5 A new user message stops the reading
- [x] 2.6 Tests: `long_text_read_by_paragraphs`, `pause_resume_and_stop`, `speak_through_the_api`, `no_voice_answers_503`, `a_new_message_stops_reading`, `the_agent_reads_aloud_on_request`, `speech_settings_validated`, `system_engine_renders_with_say` (macOS, no sound)

## 3. CLI

- [x] 3.1 `lh say` (wait + Ctrl-C, stdin, `--voice`, `--rate`, `--no-wait`, `--voices`, `--stop`, `--json`); `/say` in `lh chat`
- [x] 3.2 Tests: `read_text_aloud_from_the_terminal`, `stop_from_another_terminal`, `no_voice`, `say_command_in_chat`

## 4. Desktop

- [x] 4.1 Tauri commands `speech_status|speak|control|voices`, setting keys `speech.voice|voice_en|rate`
- [x] 4.2 «Озвучить» with pause/resume, stop, progress; bar above the composer; `/say`; stop on send
- [x] 4.3 Settings → «Голос»
- [x] 4.4 Fake speaker in the app's fake bridge; Vitest `speech.test.tsx`; Playwright `speech.spec.ts` (both themes, axe); Rust `speech_commands_reach_the_daemon`

## 5. Live checks (user, after `lh service update`)

- [ ] 5.1 Desktop: «Озвучить» under an answer with a code block and a link — code skipped, «ссылка» read; pause, resume, stop
- [ ] 5.2 Send a message while it reads — it stops
- [ ] 5.3 «Прочитай вслух свой последний ответ» in the chat — read without a card
- [ ] 5.4 `lh say "Встреча в 15:00, стоимость 500 ₽"`; Settings → «Голос»: pick Milena (Enhanced) if installed, «Прослушать»
