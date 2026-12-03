## ADDED Requirements

### Requirement: Speech settings
The settings SHALL have `speech.voice` (voice for Russian text, default unset: the first Russian voice), `speech.voice_en` (voice for English text, default unset: the engine's default), `speech.rate` (words per minute, 80-400, default 180) and `speech.piper_model` (Linux: a Piper `.onnx` model). They SHALL be changeable over `PATCH /v1/settings` without a restart; the app may write `speech.voice`, `speech.voice_en` and `speech.rate`.

#### Scenario: Speech settings validated
- **WHEN** a client sets `speech.rate` to 220, then to 500
- **THEN** the first is saved and used for the next reading, and the second is rejected naming `speech.rate`
