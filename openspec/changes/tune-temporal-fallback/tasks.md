# Tasks

## 1. Prompt and schema use

- [x] 1.1 `annotate_facts`: dates in known facts resolved by code, `[date: …]` in the prompt; `lhd` and `lh eval temporal` use it
- [x] 1.2 `parse_answer(answer, facts)`: drop an anchor that is not a known fact date
- [x] 1.3 New system prompt: per-kind fields, time-of-day vocabulary, known events, few-shot examples (not eval phrases)
- [x] 1.4 Tests: known fact dates resolved, past date without a year, unknown anchor dropped, examples parse as the schema, daemon fallback prompt carries the date, `--pipeline-only` request count

- [x] 1.5 Review 2026-12-01: a fallback from a local-model turn is not sent to a cloud default model (error asking for `expr`); test `local_turn_with_a_cloud_default_model`

## 2. Evaluation

- [x] 2.1 `lh eval temporal --pipeline-only`
- [x] 2.2 `model-008`: working hours 09:00–18:00 so gold and Now line agree
- [x] 2.3 Before/after on the model-needing subset with `openrouter/mistralai/mistral-nemo` (≤ 60 requests)
  - 2026-12-01: before 1/12; after 10/12 (48 requests; see design "Measurements"). Ollama `qwen3:8b` not measured (server busy with another run).
- [ ] 2.4 Re-run with the default ChatGPT model when its Keychain access needs no dialog (was 8/12 with the old prompt)

## 3. Verification

- [x] 3.1 fmt, clippy, tests, `openspec validate --all --strict`

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 2.4 re-run `lh eval temporal -m chatgpt/gpt-6-luna --pipeline-only` (expect ≥ 8/12, no 400).
