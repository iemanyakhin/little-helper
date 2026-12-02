## Why

ADR 0003 («Повторный замер без размышления», 2026-12-02): with reasoning off, `qwen3.5:4b` via Ollama scored 5–8 of 12 temporal fallback cases and was twice as fast as `qwen3:8b`, but one request in 12 never finished in every run (852 s once; endless `000…` output another time). `lh` sends no token limit, temperature or request deadline, and the stream is never silent, so the 120 s idle timeout does not fire: a background job (inbox triage, date extraction) can hang for 15 minutes. Results also varied between runs because sampling was left at the model's default.

## What Changes

- `ChatRequest` gains `top_p`, `stop`, `deadline` (total wall time of the call, retries and streaming included) and `idle_timeout` (longest silence between chunks), next to the existing `max_tokens` and `temperature`. Adapters map them: chat-completions `max_tokens`/`temperature`/`top_p`/`stop`; Responses `max_output_tokens`/`temperature`/`top_p` (no stop sequences in that API); Anthropic `max_tokens`/`temperature`/`top_p`/`stop_sequences`.
- `providers.yaml`: per-provider `generation` map from model id (or `*`) to defaults (`max_tokens`, `temperature`, `top_p`, `stop`, `deadline_s`, `idle_timeout_s`); request values win, then the model's entry, then `*`, field by field. The `ollama` preset bounds every call: `max_tokens` 4096, deadline 300 s, idle 30 s.
- Degenerate-output guard: a stream whose last 200 characters are one unit of up to 8 characters repeated is cut with the new error class `degenerate_output` (not retried).
- A provider that rejects `temperature`, `top_p` or stop sequences (some reasoning models) gets the request once more without that field, and the field is omitted for that provider and model afterwards, like the reasoning field; chat-completions `max_tokens` is renamed to `max_completion_tokens` when the provider asks for it.
- The temporal fallback (`lhd` time tools and `lh eval temporal`) sends temperature 0, `max_tokens` 300 and a 30 s deadline; a timeout is a miss. `lh eval temporal` reports latency (p50/p95/max), timeouts, degenerate outputs and truncated answers, and takes `--deadline`.

## Capabilities

### Modified Capabilities
- `model-providers`: generation options, per-model defaults, request deadline, degenerate-output guard, rejected sampling parameters, error class `degenerate_output`.
- `temporal`: the fallback request is bounded.

## Impact

`lh-models` (types, config, client, adapters, mock `Reply::Trickle`), `lh-time::fallback` constants, `lhd::temporal`, `lh-cli` eval. Requests without these options to providers without `generation` entries are unchanged on the wire, except for the `ollama` preset, which now sends `max_tokens: 4096` and enforces a 300 s deadline and a 30 s idle limit.
