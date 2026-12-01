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
Failures SHALL be classified as `auth`, `billing` (insufficient credits or spending limit, e.g. HTTP 402), `rate_limit` (with retry-after when given), `context_length`, `invalid_request`, `invalid_output`, `server`, `network` or `timeout`.

#### Scenario: Out of credits
- **WHEN** OpenRouter answers 402 without a `Retry-After` header
- **THEN** the call fails with `billing` and is not retried

#### Scenario: Context too long
- **WHEN** the provider rejects a request because the input exceeds the model's context window
- **THEN** the call fails with `context_length`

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
