## ADDED Requirements

### Requirement: Read aloud from the terminal
`lh say <text…>` SHALL ask the daemon to read the text aloud (`-` reads stdin) and wait until the reading ends; Ctrl-C SHALL stop it. `--voice` and `--rate` SHALL apply to this reading only, `--no-wait` SHALL return at once, `lh say --stop` SHALL stop any reading, and `lh say --voices` SHALL list the Russian and English voices as `<lang>\t<name>`. Errors SHALL be the human texts of `no_voice` and `nothing_to_say`.

#### Scenario: Read text aloud from the terminal
- **WHEN** the user runs `lh say` with Markdown text, then `lh say - --voice "Yuri (Enhanced)" --rate 220` with text on stdin, then `lh say --voices`, then `lh say` with only a code block
- **THEN** the first reads the prepared paragraphs and exits 0, the second uses that voice and rate, the voice list shows Russian and English voices only, and the last fails with «Нечего озвучить…»

#### Scenario: Stop from another terminal
- **WHEN** `lh say --no-wait` starts a long reading and `lh say --stop` runs
- **THEN** the first prints how to stop, the second prints «Остановлено.» and the speaker is idle

#### Scenario: No voice
- **WHEN** the machine has no voice
- **THEN** `lh say` fails with the «нет голоса» message and `lh say --voices` prints «Голосов нет: …»
