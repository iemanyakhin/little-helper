## ADDED Requirements

### Requirement: Generation options
A chat request MAY set `max_tokens`, `temperature`, `top_p` and stop sequences. Adapters SHALL map them: chat-completions sends `max_tokens`, `temperature`, `top_p`, `stop`; Responses sends `max_output_tokens`, `temperature`, `top_p` and no stop sequences (the API has none); Anthropic Messages sends `max_tokens`, `temperature`, `top_p`, `stop_sequences`. An option set neither by the request nor by the configuration SHALL NOT be sent (Anthropic keeps its required default `max_tokens`).

#### Scenario: Generation options on chat-completions
- **WHEN** a request sets `max_tokens` 300, temperature 0, `top_p` 0.9 and stop `</answer>` on a chat-completions provider
- **THEN** the body contains `max_tokens: 300`, `temperature: 0`, `top_p: 0.9` and `stop: ["</answer>"]`

#### Scenario: Generation options on Responses
- **WHEN** the same request goes to a Responses provider
- **THEN** the body contains `max_output_tokens: 300`, `temperature: 0`, `top_p: 0.9` and no `stop`

#### Scenario: Generation options on Anthropic Messages
- **WHEN** the same request goes to an Anthropic Messages provider
- **THEN** the body contains `max_tokens: 300`, `temperature: 0`, `top_p: 0.9` and `stop_sequences: ["</answer>"]`

#### Scenario: No generation options
- **WHEN** neither the request nor the configuration sets generation options
- **THEN** no body contains `temperature`, `top_p`, `stop`, `stop_sequences` or `max_output_tokens`, and only Anthropic's contains `max_tokens`

### Requirement: Generation defaults per model
A provider in `providers.yaml` MAY set `generation`, a map from model id (or `*` for any other model) to defaults: `max_tokens`, `temperature`, `top_p`, `stop`, `deadline_s`, `idle_timeout_s`. A request's own value SHALL win, then the model's entry, then `*`, field by field. A non-positive deadline or idle timeout, `max_tokens` 0 or an unknown field SHALL be a configuration error naming the provider.

#### Scenario: Generation defaults from configuration
- **WHEN** `providers.yaml` sets `ollama.generation` `*` to temperature 0 and `max_tokens` 512, and `qwen3:8b` to `max_tokens` 1024 and `top_p` 0.8
- **THEN** a request to `ollama/llama3` sends temperature 0 and `max_tokens` 512; one to `ollama/qwen3:8b` sends `max_tokens` 1024, `top_p` 0.8 and temperature 0; one to `ollama/qwen3:8b` with temperature 0.7 and `max_tokens` 64 sends those

#### Scenario: Invalid generation default
- **WHEN** `providers.yaml` sets `ollama.generation."*".deadline_s: 0`
- **THEN** loading fails with an error naming `ollama` and `deadline_s`

### Requirement: Ollama preset limits
The `ollama` preset SHALL set generation defaults for `*`: `max_tokens` 4096, `deadline_s` 300 and `idle_timeout_s` 30, and no temperature. Other presets SHALL set none.

#### Scenario: Ollama preset bounds every call
- **WHEN** `providers.yaml` has no `generation` for `ollama`
- **THEN** a call to any Ollama model gets `max_tokens` 4096, a 300 s deadline and a 30 s idle timeout, and a user's `"*": {deadline_s: 60}` changes only the deadline

### Requirement: Request deadline
A request MAY set a deadline: the total wall time of the call, retries, backoff and streaming included. Past it the stream SHALL end with one `timeout` error that is not retried, even if chunks keep arriving. A request MAY also set an idle timeout that replaces the provider's for that call.

#### Scenario: Slow stream past the deadline
- **WHEN** a server streams a chunk every 40 ms without end and the request deadline is 400 ms
- **THEN** the caller receives the text deltas and then one `timeout` error mentioning the deadline, within the deadline plus a small margin, and only one request was sent

#### Scenario: Deadline covers retries
- **WHEN** a server never answers, the idle timeout is 200 ms and the deadline 500 ms
- **THEN** the call fails with `timeout` after about 500 ms instead of after four idle timeouts and backoffs

#### Scenario: Idle timeout per request
- **WHEN** a server sends one chunk and then nothing, the provider's idle limit is 120 s and the request's 200 ms
- **THEN** the call ends with a `timeout` error after about 200 ms

### Requirement: Degenerate output guard
The client SHALL cut a stream whose last 200 characters of text consist of one unit of 1 to 8 characters repeated, with an error of class `degenerate_output` after the text received so far. Such an error SHALL NOT be retried.

#### Scenario: Model repeats one character
- **WHEN** a model streams `{"kind": "date", "date": "2026-12-1` followed by `00` again and again
- **THEN** the caller receives the text and then a `degenerate_output` error before 400 characters of text, and only one request was sent

#### Scenario: Varied long text passes
- **WHEN** a model streams 4000 characters of ordinary prose and a run of 150 dashes
- **THEN** the call completes normally

### Requirement: Rejected sampling parameters
When a request fails before any output with an `invalid_request` error naming `temperature`, `top_p` or a stop field that the adapter put into the body, the client SHALL retry it once without that field and, once a request gets past validation, omit it for that provider and model for the rest of its life (in memory). The field named in the error SHALL be the one dropped, not the reasoning field. A field set through `extra` SHALL never be removed.

#### Scenario: Rejected temperature is retried without it
- **WHEN** a provider answers a request with temperature 0 and reasoning off with HTTP 400 "Unsupported value: 'temperature' does not support 0 with this model"
- **THEN** the retry omits `temperature` and keeps the reasoning field, a later request to that model omits `temperature`, and another model of the provider still gets it

#### Scenario: Sampling field from extra is never dropped
- **WHEN** `temperature` is set through `extra` and the provider rejects it
- **THEN** the caller gets the `invalid_request` error and only one request was sent

### Requirement: Token limit name on chat-completions
When a chat-completions provider rejects `max_tokens` with an `invalid_request` error asking for `max_completion_tokens`, the client SHALL resend the value under that name and keep doing so for that provider and model.

#### Scenario: Token limit renamed for chat-completions
- **WHEN** a chat-completions provider answers HTTP 400 "Unsupported parameter: 'max_tokens' … Use 'max_completion_tokens' instead."
- **THEN** the retry and later requests to that model send `max_completion_tokens` with the same value and no `max_tokens`

## MODIFIED Requirements

### Requirement: Error classes
Failures SHALL be classified as `auth`, `billing` (insufficient credits or spending limit, e.g. HTTP 402), `rate_limit` (with retry-after when given), `context_length`, `invalid_request`, `invalid_output`, `server`, `network`, `timeout` or `degenerate_output` (the model got stuck repeating itself and the stream was cut).

#### Scenario: Out of credits
- **WHEN** OpenRouter answers 402 without a `Retry-After` header
- **THEN** the call fails with `billing` and is not retried

#### Scenario: Context too long
- **WHEN** the provider rejects a request because the input exceeds the model's context window
- **THEN** the call fails with `context_length`

#### Scenario: Degenerate output class
- **WHEN** the degenerate output guard cuts a stream
- **THEN** the error class is `degenerate_output`
