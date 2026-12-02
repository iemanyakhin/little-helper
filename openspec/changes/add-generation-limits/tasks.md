# Tasks

## 1. Model providers

- [x] 1.1 `ChatRequest.top_p`, `stop`, `deadline`, `idle_timeout`; adapters map `max_tokens`/`temperature`/`top_p`/`stop` per protocol
- [x] 1.2 `providers.yaml` `generation` map (model id or `*`; `max_tokens`, `temperature`, `top_p`, `stop`, `deadline_s`, `idle_timeout_s`), precedence request > model > `*`; validation; `ollama` preset defaults (4096 tokens, 300 s, idle 30 s)
- [x] 1.3 Request deadline over all attempts; per-request idle timeout
- [x] 1.4 Degenerate-output guard, error class `degenerate_output`
- [x] 1.5 Rejected `temperature`/`top_p`/stop retried once without the field and remembered per provider+model; chat-completions `max_tokens` → `max_completion_tokens`; reasoning fallback folded into the same mechanism
- [x] 1.6 Tests (mock HTTP): body mapping per adapter, defaults, deadline with a slow stream, deadline over retries, per-request idle, degenerate guard, temperature-reject retry, token-limit rename, `extra` never dropped

## 2. Temporal

- [x] 2.1 Fallback constants in `lh-time::fallback` (temperature 0, 300 tokens, 30 s); `lhd` time tools and `lh eval temporal` send them
- [x] 2.2 `lh eval temporal`: latency p50/p95/max, timeouts, degenerate, truncated, `--deadline`
- [x] 2.3 Tests: fallback request is bounded (lhd), slow model is a miss (eval)

## 3. Verification

- [x] 3.1 fmt, clippy, tests, `openspec validate --all --strict`
- [x] 3.2 Live: `lh eval temporal -m ollama/qwen3.5:4b --pipeline-only` and `qwen3:8b` on the 12 model cases, twice each; results in ADR 0003 («Замер с ограничениями генерации»)
  - 2026-12-02: `qwen3.5:4b` 6/12 and 6/12 (identical answers), p95 15.0/13.7 s, 0 timeouts, 0 degenerate; `qwen3:8b` 3/12 and 3/12, p95 29.0/26.7 s, 2 timeouts in run 2 (load average 16–25). Details in ADR 0003 «Замер с ограничениями генерации».
