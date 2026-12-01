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

### Requirement: Reasoning defaults per model
A provider in `providers.yaml` MAY set `reasoning`, a map from model id (or `*` for any other model) to a level, used when a request sets no level. A request's own level SHALL win.

#### Scenario: Per-model default from configuration
- **WHEN** `providers.yaml` sets `ollama.reasoning: {"qwen3:8b": off, "*": low}`
- **THEN** a request to `ollama/qwen3:8b` without a level sends `none`, one to `ollama/llama3` sends `low`, and a request to `ollama/qwen3:8b` with level `high` sends `high`
