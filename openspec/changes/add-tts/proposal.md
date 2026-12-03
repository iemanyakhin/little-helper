## Why

Stage A1 of `docs/plans/audio.md`: the user wants to hear an answer read aloud, but only when they ask. ADR 0009 (A0 spike) chose the system voices through `say` in a helper process on macOS (Milena compact is installed by default, rendering is faster than real time, no permissions) and espeak-ng/Piper on Linux, and found that the text needs preparation: `say` reads «15:00» as «15 часов 0 минут», README as «RADM», and Markdown, code and links are noise.

## What Changes

- New daemon speaker (`crates/lhd/src/speech.rs`): Markdown → paragraphs for speech (code blocks, tables, images and HTML skipped, links keep their text, bare URLs read as «ссылка», times, money and common abbreviations spelled out, a small pronunciation list for English terms in Russian text); each paragraph is rendered to a WAV file in a private temp folder by the engine's helper and played by another helper (`afplay` on macOS; `paplay`/`pw-play`/`aplay` on Linux); the next paragraph renders while one plays; files are deleted after playing and the folder when the reading ends. Pause/resume (SIGSTOP/SIGCONT of the player), stop, progress. A new user message in any thread stops the reading.
- `lh-platform::speech`: engine probe (`say`+`afplay`; Piper with a model, else espeak-ng, plus a player), command lines, voice list parsers for `say -v '?'` and `espeak-ng --voices`, WAV duration, pause/resume signals. Linux without a synthesizer or player answers «нет голоса: …».
- API (feature `speech`): `GET /v1/speech`, `POST /v1/speech/speak|pause|resume|stop`, `GET /v1/speech/voices`; errors `no_voice` (503) and `nothing_to_say` (400) with human texts.
- Tool `speak` (risk `read`, no approval) that runs only when the latest user message asks to hear something («прочитай вслух», «озвучь», "read it aloud").
- Settings `speech.voice` (Russian), `speech.voice_en`, `speech.rate` (80-400 wpm, default 180), `speech.piper_model` (Linux).
- CLI `lh say "<text>"` (waits, Ctrl-C stops; `-` reads stdin; `--voice`, `--rate`, `--no-wait`), `lh say --voices`, `lh say --stop`; `/say` in `lh chat`.
- Desktop: «Озвучить» under every finished answer with pause/resume, stop and a progress bar; `/say [текст]` in the composer (no text: the last answer); a bar above the composer for readings no answer owns; Settings → «Голос» (Russian and English voice lists, rate, «Прослушать», how to get more macOS voices). Sending a message stops the reading.
- Fixes along the way: read-only tool batches now see the latest user message (`ToolCtx.user_text` was empty for them).

Telegram voice answers are A3, not this change.

## Capabilities

### New Capabilities
- `speech`: the daemon speaker, its API and the `speak` tool.
- `cli-say`: `lh say`.
- `desktop-speech`: the «Озвучить» button, `/say` in the app, the voice settings.

### Modified Capabilities
- `settings`: the `speech.*` keys.
- `composer-context`: the `/say` command.

## Impact

`crates/lh-platform/src/speech.rs`, `crates/lh-proto/src/speech.rs`, `crates/lhd/src/{speech.rs,speech/text.rs,speech_api.rs,tools/speech.rs,settings.rs,threads.rs,lib.rs}`, `crates/lh-cli/src/say.rs`, `crates/lh-core` (tool name, error texts, CLI strings), `apps/desktop/src-tauri` (`speech_*` commands, setting keys), `apps/desktop/ui` (speak button, `/say`, Settings → Голос, fake speaker). Privacy: the text never leaves the machine and is not logged; audio exists only in a temp folder during the reading.
