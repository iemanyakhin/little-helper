# Tasks

## 1. Model providers

- [x] 1.1 `Reasoning` level and `ChatRequest.reasoning`
- [x] 1.2 `providers.yaml` `reasoning` map (model id or `*`), precedence request > model > `*`
- [x] 1.3 Adapters: chat-completions `reasoning_effort`, Responses `reasoning.effort`, Anthropic ignores
- [x] 1.4 Tests (mocked HTTP and request builders): Ollama preset off, Responses low, no setting, per-model default, Anthropic ignores

## 2. Temporal

- [x] 2.1 `lhd` time-tool fallback and `lh eval temporal` send reasoning `off`
- [x] 2.2 Test: fallback request disables reasoning

## 3. Verification

- [x] 3.1 One live request to Ollama `qwen3:8b` with reasoning off answers without thinking
  - 2026-12-01, Ollama 0.40.19, the chat-completions body of this adapter (`stream: true`, `"reasoning_effort": "none"`): answer "Tuesday", 2 completion tokens, no `reasoning` deltas, 4.3 s including model load.
- [ ] 3.2 fmt, clippy, tests, `openspec validate --all --strict`
- [ ] 3.3 Live temporal fallback with the default ChatGPT model and reasoning off (needs Keychain access without a dialog)
