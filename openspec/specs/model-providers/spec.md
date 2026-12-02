# model-providers Specification

## Purpose
Lets every Little Helper component talk to any supported language model through one streaming contract, independent of the vendor, so providers can be swapped without changing callers.

## Requirements

### Requirement: Protocol-based providers
A provider SHALL be defined by an id, a wire protocol (`openai-responses`, `anthropic-messages` or `chat-completions`), a base URL, an API key source and a list of model ids. A model SHALL be addressed as `<provider>/<model>`, split at the first `/` only, because model ids may themselves contain `/` (e.g. OpenRouter's `anthropic/claude-x`). A provider MAY declare extra HTTP headers sent with every request.

#### Scenario: Same protocol, different vendor
- **WHEN** provider `kimi` is configured with protocol `anthropic-messages` and base URL `https://api.moonshot.ai/anthropic`
- **THEN** requests to `kimi/<model>` use the Anthropic Messages wire format against that URL

#### Scenario: Model id containing a slash
- **WHEN** a caller requests `openrouter/anthropic/claude-x`
- **THEN** the provider is `openrouter` and the model id sent upstream is `anthropic/claude-x`

#### Scenario: Unknown model address
- **WHEN** a caller requests `nope/model-x` and no provider `nope` exists
- **THEN** the call fails with an `invalid_request` error naming the unknown provider

### Requirement: Built-in presets
Little Helper SHALL ship presets: `openai` (openai-responses, `https://api.openai.com/v1`), `kimi` (chat-completions, `https://api.moonshot.ai/v1`), `anthropic` (anthropic-messages, `https://api.anthropic.com`), `openrouter` (chat-completions, `https://openrouter.ai/api/v1`, header `X-OpenRouter-Title: Little Helper`) and `ollama` (chat-completions, `http://127.0.0.1:11434/v1`, no key). Cloud presets use key source `keychain:<provider id>`.

#### Scenario: OpenRouter attribution header
- **WHEN** a request is sent to `openrouter/<model>`
- **THEN** it carries the header `X-OpenRouter-Title: Little Helper` and the bearer key from `keychain:openrouter`

### Requirement: User configuration
Entries in `providers.yaml` in the config directory SHALL override presets field by field and MAY add new providers.

#### Scenario: Override a preset's protocol
- **WHEN** `providers.yaml` sets `kimi.protocol: openai-responses` and `kimi.base_url: https://api.moonshot.ai/v1`
- **THEN** `kimi/*` requests use the Responses format and the other preset fields stay unchanged

#### Scenario: Invalid configuration
- **WHEN** `providers.yaml` contains an unknown protocol value
- **THEN** loading fails with an error naming the file, the provider id and the bad value

### Requirement: API key sources
A provider's key SHALL come from `keychain:<account>` (OS secret store, service `little-helper`), `env:<VAR>`, or `none`. The default for presets is `keychain:<provider id>`. Key values SHALL never appear in logs, error messages, debug output or files written by Little Helper.

#### Scenario: Missing key
- **WHEN** a request is made to `openai/*` and no key exists in the configured source
- **THEN** the call fails with an `auth` error that names the source (e.g. `keychain:openai`) and how to set it (`lh secret set openai`), without contacting the network

#### Scenario: Key redaction
- **WHEN** a provider returns an error whose body echoes the request headers
- **THEN** the resulting error message does not contain the API key

### Requirement: Unified chat request
A chat request SHALL contain a model address, an optional system prompt, ordered messages (user, assistant, tool results; text and tool-call parts), optional tools (name, description, JSON-schema parameters), optional tool choice (`auto`, `none`, `required`, or a named tool), and optional `max_tokens` and `temperature`.

#### Scenario: Named tool choice
- **WHEN** a request sets tool choice to tool `time_now`
- **THEN** each adapter serializes it so the provider must call `time_now`

### Requirement: Unified response stream
The response SHALL be a stream of events: text deltas, tool calls (id, name, complete JSON arguments), usage (input and output tokens when reported), and a final `done` event with a stop reason (`end_turn`, `tool_use`, `max_tokens`, `other`).

#### Scenario: Plain text answer
- **WHEN** the model answers "Привет" in two chunks
- **THEN** the stream yields two text deltas whose concatenation is "Привет", then `done` with `end_turn`

#### Scenario: Tool call
- **WHEN** the model calls tool `time_now` with arguments `{"tz":"Europe/Moscow"}`
- **THEN** the stream yields one tool-call event with that name and arguments parsed as JSON, then `done` with `tool_use`

#### Scenario: Same events from every protocol
- **WHEN** equivalent recorded responses from the three protocols are replayed (text, tool call, usage)
- **THEN** the resulting event sequences are identical apart from ids

#### Scenario: Tool result round trip
- **WHEN** the caller sends a follow-up request containing the assistant tool call and a tool-result message with the same call id
- **THEN** each adapter serializes them in its protocol's format so the provider accepts the conversation

### Requirement: Structured output
A request MAY carry a JSON schema for the answer. Adapters SHALL use the provider's native structured-output feature when the protocol has one, and the final answer text SHALL be validated against the schema; a non-conforming answer SHALL produce a `invalid_output` error carrying the raw text.

#### Scenario: Valid structured answer
- **WHEN** a request asks for schema `{type: object, required: [kind], properties: {kind: {type: string}}}` and the model returns `{"kind":"weekday"}`
- **THEN** the call succeeds and returns the parsed JSON value

#### Scenario: Invalid structured answer
- **WHEN** the model returns `{"foo":1}` for that schema
- **THEN** the call fails with `invalid_output` and the raw text is available to the caller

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

### Requirement: Retries
`rate_limit`, `server`, `network` and `timeout` errors that occur before any event was emitted SHALL be retried up to 3 times with exponential backoff, respecting retry-after capped at 30 s. Other classes SHALL NOT be retried. A stream that fails after emitting events SHALL end with an error event and SHALL NOT be retried.

#### Scenario: Rate limited then success
- **WHEN** the provider answers 429 with `retry-after: 1` once and then succeeds
- **THEN** the caller receives the successful stream and no error

#### Scenario: Authentication failure is not retried
- **WHEN** the provider answers 401
- **THEN** exactly one request is sent and the call fails with `auth`

#### Scenario: Stream breaks midway
- **WHEN** the connection drops after two text deltas
- **THEN** the caller receives the two deltas and then a `network` error event, and no new request is sent

### Requirement: Timeouts
Requests SHALL use a 10 s connect timeout, and a stream SHALL fail with `timeout` if no bytes arrive for 120 s (configurable per provider).

#### Scenario: Silent server
- **WHEN** a server accepts the connection but sends nothing
- **THEN** the call fails with `timeout` after the idle limit

### Requirement: Tolerant stream parsing
Stream parsers SHALL ignore SSE comment lines (starting with `:`, e.g. OpenRouter's `: OPENROUTER PROCESSING` keep-alive) and unknown event types, and SHALL turn an error delivered inside the stream (e.g. a Chat Completions chunk with an `error` object or `finish_reason: "error"`) into an error event classified by its code.

#### Scenario: Keep-alive comments
- **WHEN** a stream contains `: OPENROUTER PROCESSING` lines between data events
- **THEN** the resulting events are the same as without those lines

#### Scenario: Error chunk mid-stream
- **WHEN** a Chat Completions stream sends a text delta and then a chunk with `error: {code: 502, message: "upstream"}` and `finish_reason: "error"`
- **THEN** the caller receives the text delta and then a `server` error event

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
