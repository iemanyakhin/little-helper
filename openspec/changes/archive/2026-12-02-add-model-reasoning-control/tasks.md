# Tasks

## 1. Model providers

- [x] 1.1 `Reasoning` level and `ChatRequest.reasoning`
- [x] 1.2 `providers.yaml` `reasoning` map (model id or `*`), precedence request > model > `*`
- [x] 1.3 Adapters: chat-completions `reasoning_effort`, Responses `reasoning.effort`, Anthropic ignores
- [x] 1.4 Tests (mocked HTTP and request builders): Ollama preset off, Responses low, no setting, per-model default, Anthropic ignores

- [x] 1.5 Retry once without the reasoning field when the provider rejects it with `invalid_request` (reasoning/effort/unsupported parameter), remember `(provider, model)` in memory; tests: retry then omitted (chat-completions, Responses), per model, other 400 not retried, no field no retry

## 2. Temporal

- [x] 2.1 `lhd` time-tool fallback and `lh eval temporal` send reasoning `off`
- [x] 2.2 Test: fallback request disables reasoning

## 3. Verification

- [x] 3.1 One live request to Ollama `qwen3:8b` with reasoning off answers without thinking
  - 2026-12-01, Ollama 0.40.19, the chat-completions body of this adapter (`stream: true`, `"reasoning_effort": "none"`): answer "Tuesday", 2 completion tokens, no `reasoning` deltas, 4.3 s including model load.
- [x] 3.4 Live check on OpenRouter with reasoning off (2026-12-01, chat-completions, `"reasoning_effort": "none"`)
  - `mistralai/mistral-nemo` (no reasoning support listed): HTTP 200, "Tuesday", 0 reasoning tokens — OpenRouter drops the field.
  - `openai/gpt-5-mini`: HTTP 400 "Reasoning is mandatory for this endpoint and cannot be disabled." With 1.5, `lh eval temporal --model openrouter/openai/gpt-5-mini` on one model case passes (retry without the field).
- [x] 3.2 fmt, clippy, tests, `openspec validate --all --strict`
- [ ] 3.3 Live temporal fallback with the default ChatGPT model and reasoning off (needs Keychain access without a dialog)

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 3.3 live temporal fallback on chatgpt/gpt-6-luna with reasoning off (needs Keychain access without a dialog).
