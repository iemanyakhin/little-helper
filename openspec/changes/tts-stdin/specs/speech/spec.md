## ADDED Requirements

### Requirement: Text to read on stdin
The text to read aloud SHALL be passed to the system voices (`say`, espeak-ng, the `piper` program) on standard input and SHALL never be in their arguments, on disk or in the log. The downloaded Piper voices' helper (`sherpa-onnx-offline-tts` 1.13.x) takes the text only as an argument; until it can read input, it is the one documented exception (ADR 0009).

#### Scenario: System voices read the text from stdin
- **WHEN** the render commands of `say`, espeak-ng and `piper` are built
- **THEN** their arguments hold the voice, rate and output file and a stdin flag (`-f -`, `--stdin`, none for piper), and never the text
