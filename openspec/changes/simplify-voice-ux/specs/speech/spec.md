## ADDED Requirements

### Requirement: Natural voices
The daemon SHALL offer Piper neural voices for Russian and English in the `catalog` of `GET /v1/speech/voices` (id `piper:<voice>`, state `missing|downloading|ready|failed`, progress) where an engine build exists, and download one on `POST /v1/speech/voices/download {voice}` (202; 400 for an unknown voice) with the engine and espeak-ng data when missing, into `<cache>/tts/piper/`, checking each archive's SHA-256. The text SHALL never be written to disk or logged.

#### Scenario: Download a natural voice
- **WHEN** a voice is downloaded (the request repeated while it runs)
- **THEN** one download runs, the catalog shows progress and ends `ready`, `engine_bytes` drops to 0, and only the engine program, its library, the espeak-ng data and the voice's model and tokens are in `<cache>/tts/piper/` — no partial file, nothing outside the folder

#### Scenario: A corrupted voice download is discarded
- **WHEN** the downloaded archive does not match its SHA-256
- **THEN** the voice is `failed` with «SHA-256 mismatch», no voice folder or partial file is left, and the system voice still reads

#### Scenario: Only the needed archive entries are extracted
- **WHEN** archives hold other tools, `..` paths or extra copies of the espeak-ng data
- **THEN** they are skipped, and the helper gets the model, tokens, espeak-ng data, rate as a length scale and the text last (a leading `-` padded)

### Requirement: Reading aloud is routed as class tts
When the settings name no voice for a language (or a Piper voice that is gone), the engine SHALL be chosen as the media class `tts`: the `classes.tts` chain of `policy.yaml`, else `local/piper` then `local/system`, the first with a voice for that language. Cloud synthesizers SHALL be refused until a cloud stage adds them; a `local-only` project SHALL never use one. `GET /v1/speech/voices` SHALL report `default_voice` and `default_voice_en`.

#### Scenario: Reading aloud is routed as class tts
- **WHEN** both engines have voices, only the system has one, none has one, or the policy lists a cloud synthesizer first
- **THEN** `local/piper`, then `local/system` is chosen, nothing is chosen with «Озвучивание недоступно: …», and the cloud entry is skipped as not available (as private for a local-only project)

#### Scenario: A downloaded natural voice reads by default
- **WHEN** a Russian Piper voice is ready, the settings name no voice and a Russian-and-English text is read
- **THEN** the Russian paragraph is rendered by the Piper helper with that voice and the English one by the system voice, and every played file is gone afterwards

#### Scenario: macOS enhanced voices are picked up automatically
- **WHEN** the system lists Milena, Milena (Enhanced), Yuri (Premium) and no Piper voice is ready
- **THEN** Russian is read with Yuri (Premium); a Piper voice, once ready, wins over all of them

#### Scenario: Telegram voice replies use the chosen engine
- **WHEN** a voice reply is rendered with a Piper voice ready
- **THEN** the Russian paragraph comes from the Piper helper, the English one from the system voice, joined into one recording

### Requirement: The best system voice is preferred
On the system engine the voice used when none is chosen SHALL be the best one: macOS Premium, then Enhanced, then compact; for English a compact voice leaves the engine's default.

#### Scenario: Best system voice when no natural voice is ready
- **WHEN** the system lists Milena, Milena (Enhanced) and Yuri (Premium) and the settings name no voice
- **THEN** `default_voice` is Yuri (Premium)

### Requirement: The first sound comes after one sentence
A reading SHALL split the first sentence (at least 24 characters) off the first paragraph, so the first sound waits only for that sentence; the daemon SHALL log the time from the request to the first rendered audio with the engine.

#### Scenario: The first sound comes after one sentence
- **WHEN** a reading starts with a paragraph of three sentences
- **THEN** its first sentence is rendered alone and the rest of the paragraph next; a short first sentence or a single one stays whole
