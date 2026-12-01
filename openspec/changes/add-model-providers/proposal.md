## Why

Phase 1 (docs/concept.md §5.8, §8) starts with talking to models. Everything else — agent loop, memory extraction, GTD clarify — sits on one provider-independent interface. The user's chosen providers are OpenAI (incl. Codex models), Kimi (Moonshot), Anthropic and OpenRouter (one key for many vendors' models), plus local OpenAI-compatible servers later. Three wire protocols cover all of them, so the interface must be protocol-based, not vendor-based.

## What Changes

- New crate `lh-models`: one streaming chat interface (messages, system prompt, tools with JSON-schema parameters, structured JSON output) with three protocol adapters — OpenAI Responses, Anthropic Messages, OpenAI Chat Completions.
- Provider configuration in `providers.yaml` (config dir), with built-in presets for `openai`, `kimi`, `anthropic`, `openrouter`, `ollama`; per-provider extra headers; model ids may contain `/`.
- API keys resolved from the OS secret store (service `little-helper`) or an environment variable; never written to config, logs or errors.
- `lh-platform::secrets`: read/write/delete secrets via macOS Keychain or Linux Secret Service.
- Uniform error classes and retry policy across providers.
- CLI: `lh models` (list configured providers/models and whether a key is present; `--remote` fetches a provider's catalog, e.g. OpenRouter), `lh ask` (one-shot streamed answer, optional `--json-schema`), `lh secret set|delete` (stores a key, reading it from a hidden prompt or stdin).
- Test suite replays recorded HTTP streams per protocol — no network or keys needed in CI.

Out of scope: model routing policies and budgets (`add-model-routing`, Ф5), threads and the agent loop (next changes), embeddings, local model runs on the 8 GB dev Mac (paused, ADR 0003), the daemon API for chat.

## Capabilities

### New Capabilities
- `model-providers`: provider configuration, the unified streaming chat contract, tool calls, structured output, errors and retries.
- `platform-secrets`: storing and reading API keys in the OS secret store.
- `cli-models`: `lh models`, `lh ask`, `lh secret` commands.

### Modified Capabilities
None.

## Impact

New crate `lh-models`; `lh-platform` gains `secrets`; `lh-cli` gains commands. Enables TLS in `reqwest` (rustls with the `ring` provider to avoid a C/cmake build of aws-lc). New deps: `keyring`, `serde_yaml` (or `serde_norway`), `eventsource-stream`/SSE parsing, `futures`, `rpassword`.
