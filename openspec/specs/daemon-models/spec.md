# daemon-models Specification

## Purpose
Lets clients show which models are usable and change the default model through the daemon API instead of reading local files.

## Requirements

### Requirement: List models
`GET /v1/models` SHALL return the configured providers with protocol, model ids and key status (`ok`, `missing`, `not_needed`, `signed_in`, `signed_out`), and for the `chatgpt` provider the signed-in account's visible model catalog. Key values and tokens SHALL never be included.

#### Scenario: Missing key shown
- **WHEN** no OpenAI key is stored and a client lists models
- **THEN** the `openai` entry has key status `missing` and no secret fields

### Requirement: Default model setting over the API
`GET /v1/settings` SHALL return `default_model`; `PATCH /v1/settings` with `{"default_model": "<provider>/<model>"}` SHALL validate the address against configured providers, write it to `settings.yaml` and apply it to the next turn. An unknown provider SHALL be rejected with 400 `invalid_request`.

#### Scenario: Change default model
- **WHEN** a client sets `default_model` to `chatgpt/gpt-6-luna`
- **THEN** `settings.yaml` contains it and the next message without a model uses it

#### Scenario: Unknown provider rejected
- **WHEN** a client sets `default_model` to `nope/x`
- **THEN** the response is 400 `invalid_request` and the file is unchanged
