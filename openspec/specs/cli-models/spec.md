# cli-models Specification

## Purpose
Gives the user a direct way to configure keys, see which models are usable and get a one-shot answer from any model before the full agent exists.

## Requirements

### Requirement: List models
`lh models` SHALL print each configured provider with its protocol, base URL, model ids and key status (`key: ok`, `key: missing (<source>)`, `key: not needed`), without printing key values. `--json` SHALL print the same data as JSON.

#### Scenario: Key missing for a preset
- **WHEN** no `openai` secret is stored and the user runs `lh models`
- **THEN** the `openai` line shows `key: missing (keychain:openai)`

### Requirement: Store a secret
`lh secret set <account>` SHALL read the value from a hidden terminal prompt, or from stdin when stdin is not a terminal, and store it in the OS secret store; `lh secret delete <account>` SHALL remove it. The value SHALL NOT be accepted as a command-line argument.

#### Scenario: Set from stdin
- **WHEN** the user runs `printf 'sk-test' | lh secret set kimi`
- **THEN** the secret `kimi` holds `sk-test` and the output does not contain the value

### Requirement: One-shot ask
`lh ask -m <provider/model> <prompt>` SHALL stream the model's text to stdout as it arrives and print token usage to stderr at the end. `--system <text>` sets a system prompt. `--json-schema <file>` requests structured output and prints the validated JSON. Errors SHALL print their class and message to stderr and exit with status 1.

#### Scenario: Streaming answer
- **WHEN** the user runs `lh ask -m kimi/<model> "Скажи привет"` against a working provider
- **THEN** text appears incrementally on stdout and the exit status is 0

#### Scenario: Missing key
- **WHEN** the key for the provider is missing
- **THEN** stderr shows the `auth` error with the `lh secret set` hint and the exit status is 1

### Requirement: Remote model catalog
`lh models <provider> --remote [--filter <text>]` SHALL fetch the provider's model list from its `/models` endpoint (OpenAI-compatible shape `data[].id`) and print matching ids, so the user can pick OpenRouter models without copying ids from the website.

#### Scenario: Filter OpenRouter catalog
- **WHEN** the user runs `lh models openrouter --remote --filter claude`
- **THEN** only model ids containing `claude` are printed, each usable as `openrouter/<id>`
