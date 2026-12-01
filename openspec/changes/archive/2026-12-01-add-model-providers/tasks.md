# Tasks

## 1. Secrets

- [x] 1.1 `lh-platform::secrets`: `SecretStore` trait, OS implementation via `keyring` (service `little-helper`), in-memory implementation for tests; "not found" vs "unavailable" errors with `env:` hint
- [x] 1.2 Tests: store/read/delete roundtrip and missing secret (in-memory); real Keychain roundtrip as `#[ignore]` test; unavailable-store error text

## 2. lh-models core

- [x] 2.1 Crate skeleton, TLS setup (reqwest + rustls ring provider), `Secret` newtype with redacted Debug/Display
- [x] 2.2 Types: request, messages/parts, tools, tool choice, events, stop reasons, `ModelError` classes
- [x] 2.3 Provider config: presets (openai, kimi, anthropic, ollama), `providers.yaml` field-wise merge, key sources `keychain:`/`env:`/`none`, model address parsing
- [x] 2.5 OpenRouter: preset with `X-OpenRouter-Title` header, provider `headers` field, model address split at first `/`, `billing` class for 402
- [x] 2.4 Tests: model id with slash (`openrouter/anthropic/claude-x`), OpenRouter header sent, preset override, invalid protocol error names file/provider/value, unknown provider → `invalid_request`, missing key → `auth` with hint and no network call

## 3. Protocol adapters

- [x] 3.1 Mock SSE server + fixture loader (`tests/fixtures/<protocol>/`), fixtures README marking doc-derived cases
- [x] 3.2 OpenAI Responses adapter: request building (instructions, input items, function tools, tool outputs, `text.format` json_schema), SSE parsing, error classification
- [x] 3.3 Anthropic Messages adapter: request building (system, content blocks, tool_use/tool_result, forced `emit_result` tool for schema), SSE parsing, error classification
- [x] 3.4 Chat Completions adapter: request building (messages, tools, tool_calls/tool role, `response_format`), SSE parsing with tool-call argument accumulation, error classification
- [x] 3.6 Tolerant SSE parsing: ignore `:` comment lines and unknown events; in-stream error chunks (Chat Completions `error` / `finish_reason: error`) → classified error event; tests for both
- [x] 3.5 Tests per adapter: plain text, tool call, tool-result round trip (golden request JSON), usage; cross-protocol test that equivalent fixtures yield identical event sequences

## 4. Client behavior

- [x] 4.1 Retry loop (before first event only, backoff + retry-after cap 30 s), connect 10 s / idle 120 s timeouts, mid-stream error event
- [x] 4.2 Structured output: schema validation of final answer, `invalid_output` with raw text
- [x] 4.3 Tests: 429-then-success, 401 single request, stream drop after two deltas, silent server timeout (short idle limit in test), valid/invalid structured answers, key redaction in errors

## 5. CLI

- [x] 5.1 `lh secret set|delete` (hidden prompt / stdin, never argv)
- [x] 5.2 `lh models [--json]` with key status
- [x] 5.3 `lh ask -m <provider/model> [--system] [--json-schema <file>] <prompt>` streaming, usage to stderr, exit codes
- [x] 5.5 `lh models <provider> --remote [--filter]` (OpenAI-compatible `/models`), test against mock
- [x] 5.4 Tests: `lh models` shows missing key; `secret set` from stdin does not echo value (in-memory store via env switch); `ask` against mock server streams text; `ask` with missing key exits 1 with hint

## 6. Verification

- [x] 6.1 fmt, clippy `-D warnings`, `cargo test --workspace`, `openspec validate --all --strict`
- [x] 6.2 Live smoke per provider once keys exist (`lh ask` text + tool call + schema), re-record fixtures with `LH_RECORD=1`, note results in the change
  - 2026-12-01 openrouter attempt: key in `keychain:openrouter` is a *management* key → `HTTP 403 Management key does not have permission`, classified `auth`, not retried (2 requests, `lh ask` text + json-schema, model `mistralai/mistral-nemo`). Needs an inference API key (openrouter.ai/settings/keys); no fixtures recorded yet.
  - 2026-12-01 openrouter with an inference key: `lh ask` text ("Париж") and `--json-schema` OK; recorder (`LH_RECORD=1`) captured text, tool call and structured streams as `tests/fixtures/chat-completions/live_openrouter_*.sse` (no key inside), covered by `adapters::live_openrouter` tests.
  - 2026-12-01 bug found live: client sent `content-type` twice (`.json()` + protocol headers); OpenAI's ChatGPT-plan route rejected it with 400 "Unsupported content type". Fixed in `client.rs`; regression test `exactly_one_content_type_header`.
  - 2026-12-01 kimi and openai: keys present in the Keychain but rejected with 401 (`invalid_authentication_error` / `invalid_api_key`, key redacted in the message). Not retried. Needs valid platform keys; live smoke for these two is still open.

## Workflow follow-up

- Archive after CI is green on macOS and Linux and live smoke for at least one cloud provider passed.
