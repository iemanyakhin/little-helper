## ADDED Requirements

### Requirement: Reasoning control
A chat request MAY set a reasoning level (`off`, `low`, `medium`, `high`). Adapters SHALL map it to the protocol's field: chat-completions sends `reasoning_effort`, Responses sends `reasoning.effort` (both `none` for `off`), Anthropic Messages SHALL ignore it. Without a level from the request or the configuration no reasoning field SHALL be sent.

#### Scenario: Reasoning off on the Ollama preset
- **WHEN** a request to `ollama/qwen3:8b` sets reasoning `off`
- **THEN** the chat-completions body sent to Ollama contains `"reasoning_effort": "none"`

#### Scenario: Reasoning level on Responses
- **WHEN** a request to a Responses provider sets reasoning `low`
- **THEN** the body contains `"reasoning": {"effort": "low"}`

#### Scenario: No reasoning setting
- **WHEN** neither the request nor the provider configuration sets reasoning
- **THEN** the body of every protocol contains neither `reasoning_effort` nor `reasoning`

#### Scenario: Protocol without reasoning control
- **WHEN** a request to an Anthropic Messages provider sets reasoning `off`
- **THEN** the body contains no reasoning or thinking field

### Requirement: Rejected reasoning field
When a request carrying a reasoning field set by the adapter fails before any output with an `invalid_request` error mentioning reasoning, effort or an unsupported parameter, the client SHALL retry it once without that field. When the retry gets past request validation, the client SHALL omit the field for that provider and model for the rest of its life (in memory). Other `invalid_request` errors SHALL NOT be retried; a field set through `extra` SHALL never be removed.

#### Scenario: Rejected reasoning is retried without the field
- **WHEN** a provider answers a request with reasoning `off` with HTTP 400 "Unsupported parameter: 'reasoning_effort'" and then accepts the same request without the field
- **THEN** the caller gets the answer, and a later request to the same provider and model is sent without the field while another model of that provider still gets it

#### Scenario: Other bad request is not retried without reasoning
- **WHEN** a request with reasoning `off` fails with HTTP 400 whose message does not mention reasoning, effort or an unsupported parameter
- **THEN** the caller gets the `invalid_request` error and only one request was sent

### Requirement: Reasoning defaults per model
A provider in `providers.yaml` MAY set `reasoning`, a map from model id (or `*` for any other model) to a level, used when a request sets no level. A request's own level SHALL win.

#### Scenario: Per-model default from configuration
- **WHEN** `providers.yaml` sets `ollama.reasoning: {"qwen3:8b": off, "*": low}`
- **THEN** a request to `ollama/qwen3:8b` without a level sends `none`, one to `ollama/llama3` sends `low`, and a request to `ollama/qwen3:8b` with level `high` sends `high`
