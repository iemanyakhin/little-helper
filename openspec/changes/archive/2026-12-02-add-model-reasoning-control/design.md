## Context

ADR 0003 (2026-12-01): with thinking on, `qwen3.5:4b` and `qwen3:8b` via Ollama did not answer a temporal fallback request within minutes; with `"reasoning_effort": "none"` added by a proxy on `/v1/chat/completions` they answered in 20–50 s with empty `reasoning`. The `ollama` preset uses Ollama's OpenAI-compatible endpoint (`http://127.0.0.1:11434/v1`, chat-completions protocol), not the native `/api/chat` where the field is `think`.

## Decisions

- **One provider-independent level, mapped per adapter.** `Reasoning::{Off, Low, Medium, High}`; wire value `none|low|medium|high`.
  - chat-completions: top-level `reasoning_effort`. This is OpenAI's Chat Completions field; Ollama's OpenAI-compatible endpoint accepts it and maps `none` to `think: false` and the other levels to thinking on. We do not send Ollama's native `think` there: it is not part of that endpoint's request type.
  - Responses: `reasoning: {"effort": …}`.
  - Anthropic Messages: ignored. The adapter never sends `thinking`, and extended thinking is off unless requested.
- **Precedence:** request value, else `providers.yaml` `reasoning[<model id>]`, else `reasoning["*"]`, else nothing is sent. The caller knows what the call needs (the temporal fallback needs a fast answer); the configuration is the default for calls that do not care, e.g. `ollama: {reasoning: {"qwen3:8b": off}}` for chat. `extra` still overrides everything (it is merged last), which is the escape hatch for a provider that rejects a value.
- **Temporal fallback sends `off` for every provider.** The fallback is a small structured extraction; thinking adds minutes locally and cost in the cloud. Not adding a provider-specific exception keeps one behavior to test.
- **A rejected reasoning field is dropped, not fatal** (added 2026-12-01). Since the temporal fallback sends `off` everywhere, a model without reasoning control (or one that does not accept `none`) would fail it with a 400. The client retries such a request once without the field and remembers `(provider, model)` in memory for the client's (daemon's) life, so later calls omit it without a failed request first. A rejection is recognized by class `invalid_request` plus a message mentioning `reasoning`, `effort` or `unsupported parameter`; it is remembered only when the retry gets past validation, so a generic "unsupported parameter" about some other field does not disable reasoning. Not persisted: a model may gain support, and one failed request per daemon start is cheap. A field set through `extra` is the user's explicit choice and is never removed.
- **No preset default.** The `ollama` preset gets no `reasoning` map: chat with a local model keeps the model's own default unless the user configures it.

## Risks

- A cloud model that does not accept effort `none` (older reasoning models accept only `minimal`/`low`, non-reasoning models reject the field) costs one failed request per daemon start, then runs without the field, i.e. with its default reasoning (it may think). `extra` remains the escape hatch for a value other than `none`.
- Accuracy of the cloud fallback with reasoning off is not re-measured in this change.
