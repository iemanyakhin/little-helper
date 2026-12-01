## Why

The local-model temporal run on the MacBook Pro (ADR 0003, «Возобновление на MacBook Pro», 2026-12-01) showed that Ollama `qwen3*` models think by default: `lh` sends a plain `/v1/chat/completions` request without a reasoning parameter, and the first fallback request with `qwen3.5:4b` did not finish in 8 or 15 minutes. The measurements were only possible through a proxy that added `"reasoning_effort": "none"`. A temporal fallback needs a short, bounded answer, not a chain of thought; `lh` must be able to switch reasoning off itself.

## What Changes

- `ChatRequest.reasoning`: optional `off | low | medium | high`; unset leaves the model's default.
- `providers.yaml`: per-provider `reasoning` map from model id (or `*`) to a default level, used when a request sets none; a request's own value wins.
- Adapters: chat-completions sends `reasoning_effort` (`none` for off; Ollama's OpenAI-compatible endpoint maps it to `think`), Responses sends `reasoning.effort`, Anthropic Messages ignores it (extended thinking is never enabled there).
- The temporal fallback (`lhd` time tools and `lh eval temporal`) sends `reasoning: off`, for every provider including the `ollama` preset.

## Capabilities

### Modified Capabilities
- `model-providers`: reasoning control in the unified request and provider configuration.
- `temporal`: the model fallback asks for no reasoning.

## Impact

`lh-models` (`types::Reasoning`, `ChatRequest.reasoning`, `ProviderConfig.reasoning`, `providers.yaml` key `reasoning`, chat-completions and Responses builders), `lhd::temporal`, `lh-cli` eval. Requests that do not set reasoning and providers without a `reasoning` entry are unchanged on the wire.
