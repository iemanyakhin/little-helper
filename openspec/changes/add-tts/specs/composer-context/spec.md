## ADDED Requirements

### Requirement: Say command
The built-in commands SHALL include `say [текст]`, which reads the text aloud without the model; without text it SHALL read the thread's latest answer (the app; `lh chat --thread`), and without an answer it SHALL say there is nothing to read.

#### Scenario: Say command in chat
- **WHEN** the user sends `/say Привет из чата` in `lh chat`, and `/say` with no text and no thread
- **THEN** the text is read and no message is posted, and the second prints the usage

#### Scenario: Say reads text or the last answer without the model
- **WHEN** the user sends `/say Привет, мир` and then `/say` in the app
- **THEN** the text is read with source `say` (shown in the bar above the composer), then the last answer is read with its message source, and no message is sent
