## ADDED Requirements

### Requirement: Reading aloud on request
The daemon SHALL read text aloud only when a client asks (`POST /v1/speech/speak {text, source?, voice?, rate?}`, 202 with the status), paragraph by paragraph with the machine's own voices. `GET /v1/speech` SHALL report `state` (`idle`, `preparing`, `playing`, `paused`), `source`, `paragraph`, `paragraphs` and `progress`. Russian paragraphs SHALL use `speech.voice` (unset: the first Russian voice), English ones `speech.voice_en`, at `speech.rate`. The feature group is `speech`.

#### Scenario: Speak through the API
- **WHEN** a client posts a Markdown answer with a heading, a code block, a link and an English paragraph with source `msg-7`
- **THEN** the answer is 202 with 3 paragraphs and source `msg-7`, the engine renders the Russian paragraphs with the Russian voice and the English one with `speech.voice_en`, progress ends at 1.0, `GET /v1/speech/voices` lists only Russian and English voices, and a text of only code is rejected with 400 `nothing_to_say`

### Requirement: Nothing stored after playback
Each paragraph SHALL be rendered by a helper process into a WAV file in a private temporary folder and played by another helper, the next one rendered while one plays. Every file SHALL be deleted after it was played and the folder when the reading ends or is replaced; the text SHALL NOT be logged.

#### Scenario: Long text read by paragraphs
- **WHEN** a text with two paragraphs and a code block between them is read
- **THEN** two paragraphs are rendered in order, and after the reading no rendered file and no temporary folder remain

### Requirement: Reading control
`POST /v1/speech/pause|resume|stop` SHALL control the reading. A new reading SHALL replace the current one, and a new user message in any thread SHALL stop it.

#### Scenario: Pause, resume and stop
- **WHEN** a reading plays and the client pauses, resumes and stops it
- **THEN** the state goes `paused`, `playing`, `idle`, and the paragraph rendered ahead is never played

#### Scenario: A new message stops reading
- **WHEN** a reading plays and the user posts a message in a thread
- **THEN** the speaker is `idle` before the turn starts

### Requirement: Text preparation for speech
Before reading, the daemon SHALL turn Markdown into plain paragraphs: code, tables, rules, images and HTML tags skipped, link text kept, bare URLs read as «ссылка», emphasis, list markers and emoji removed, list items and headings ending with a pause. Paragraphs longer than 600 bytes SHALL be split at sentence ends.

#### Scenario: Markdown stripped for speech
- **WHEN** an answer has a bold heading, a link, inline code, a code block, a table, a list with an emoji, a bare URL, an image, a rule and a quote with HTML
- **THEN** the paragraphs are the heading, the sentence with the link text, the list as one paragraph of sentences, «Подробности: ссылка.» and the quote text

### Requirement: Spoken forms in Russian text
In Russian paragraphs times (`15:00`), amounts with ₽, руб., $ or € and common abbreviations (т.е., см., п.) SHALL be spelled out, and a short list of English terms SHALL get a Russian pronunciation; English paragraphs SHALL stay as written.

#### Scenario: Times, money and abbreviations spoken
- **WHEN** Russian text says «в 15:00», «в 9:05», «500 ₽», «21₽», «$12», «См. п. 3.2, т.е.» and «README»
- **THEN** it is read as «15 ноль-ноль», «9 ноль 5», «500 рублей», «21 рубль», «12 долларов», «Смотри пункт 3.2, то есть» and «ридми», while an English paragraph keeps «9:30» and «README»

### Requirement: System voices
On macOS the speaker SHALL render with `say` and play with `afplay`; on Linux it SHALL use Piper when `speech.piper_model` names an existing model and `piper` is installed, else `espeak-ng`, played with `paplay`, `pw-play` or `aplay`. The text SHALL reach the helper on stdin. `GET /v1/speech/voices` SHALL list the Russian and English voices, Russian first.

#### Scenario: Voices listing parser
- **WHEN** `say -v '?'` lists voices with spaces and parentheses in their names, and `espeak-ng --voices` lists its table
- **THEN** names, locales and languages are parsed, and the Russian/English list puts Milena first and leaves out French

### Requirement: No voice
Without a synthesizer or player, speaking SHALL fail with 503 `no_voice` and a message starting «нет голоса:» that says what to install, and the voice list SHALL carry that message instead of voices.

#### Scenario: No voice on Linux
- **WHEN** Linux has a player but no espeak-ng or Piper (or a synthesizer but no player)
- **THEN** the probe answers «нет голоса: …» naming espeak-ng (or the players), `POST /v1/speech/speak` answers 503 `no_voice` with that message, and the voice list is empty with the message

### Requirement: Speak tool
The agent SHALL have a `speak {text}` tool of risk `read` that runs without an approval card, but only when the latest user message asks to hear something («вслух», «озвуч», «голосом», "aloud", "speak", "/say"); otherwise it SHALL return an error telling the model to answer in text. It SHALL start the reading and return at once.

#### Scenario: The agent reads aloud on request
- **WHEN** the user writes «Прочитай вслух план на завтра» and the model calls `speak`, and later asks «Какой план на завтра?» and the model calls `speak` again
- **THEN** the first call reads the text without an approval card, and the second returns an error and reads nothing
