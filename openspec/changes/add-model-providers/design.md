## Context

First real dependency on external services. No API keys are available yet (user will add them to the Keychain), and local models must not run on the 8 GB dev Mac (ADR 0003). So the implementation must be fully testable offline, against recorded HTTP exchanges, and verified live later with one command per provider.

## Goals / Non-Goals

**Goals:** one streaming contract for three protocols; correct tool-call and tool-result round trips; structured output; consistent errors/retries; keys only in the OS secret store or env.

**Non-Goals:** routing, budgets, cost accounting, embeddings, multimodal input, provider-specific "reasoning" controls beyond passing an opaque `extra` map, prompt caching.

## Decisions

1. **Crate `lh-models`** with:
   - `types`: `ChatRequest`, `Message { role, parts: Vec<Part> }`, `Part::{Text, ToolCall{id,name,args}, ToolResult{call_id, content, is_error}}`, `ToolSpec`, `ToolChoice`, `Event::{TextDelta, ToolCall, Usage, Done(StopReason), Error(ModelError)}`.
   - `trait Protocol { fn build(&self, req, model, cfg) -> HttpRequest; fn auth(&self, key) -> (header, value); fn parser(&self, req) -> Box<dyn StreamParser>; fn models_url(&self, cfg); fn classify(status, headers, body) -> ModelError }` — one impl per wire protocol; vendors are just config. *(Implemented shape, 2026-12-01: `build` never sees the key, so an `HttpRequest` is safe to log and compare in golden tests; the client adds the auth header as a sensitive header. Parsing is an incremental `StreamParser` fed by a small in-crate SSE parser (`sse.rs`, comments and unknown events ignored) instead of `parse_stream(bytes) -> Stream` and `eventsource-stream`: a sync state machine is easier to test and lets the client apply the idle timeout per read.)*
   - Event order is normalized across protocols: text deltas and tool calls as they complete, then one `Usage` (when reported), then `Done`.
   - `Client` = registry of providers + key resolution + retry loop; returns `impl Stream<Item = Event>`.
   Alternative (an existing crate such as `genai`/`rig`) rejected per concept §6: we need exact control over tool-call streaming, error classes and record/replay.
2. **Tool-call streaming:** adapters accumulate partial argument deltas internally and emit one `ToolCall` event with complete, parsed JSON. Callers never see partial JSON. Invalid JSON arguments → `invalid_output` error event.
3. **Structured output mapping:** Responses → `text.format = {type: json_schema, strict: true}`; Chat Completions → `response_format = {type: json_schema}`; Anthropic Messages has no native JSON-schema mode in our assumptions → forced single tool `emit_result` with the schema as parameters, its arguments become the answer. Validation with `jsonschema` crate in all cases. *(Deviation: `strict` is `true` only when the schema's top level has `additionalProperties: false`; OpenAI strict mode rejects open schemas such as the spec's example, and our own validation runs either way.)*
4. **Retries** live in `Client`, not adapters; only before the first event. Backoff 1 s, 2 s, 4 s (+ jitter), capped by retry-after ≤ 30 s.
5. **TLS:** `reqwest` with `rustls-no-provider` + `rustls` `ring` feature, installing the ring provider at startup — avoids aws-lc-sys (C + cmake, heavy build on 8 GB). Root certs via `rustls-platform-verifier` (pulled by reqwest) so corporate CAs from the OS store work.
6. **Secrets:** `keyring` crate (apple-native on macOS, sync-secret-service on Linux) behind `lh_platform::secrets::{get,set,delete}` returning `Result<Option<String>>`. Tests use an in-memory `SecretStore` trait object; one ignored-by-default test exercises the real Keychain. *(Implemented: `keyring` 3.6 — 4.x is a new store architecture; Linux builds need `libdbus-1-dev` (CI installs it). Test switch: `LH_SECRET_STORE=memory` selects the in-memory store; with `LH_HOME` set it persists to `$LH_HOME/secrets.test.json` (plain text, test-only) so separate `lh` processes share it. Keyring `PlatformFailure`/`NoStorageAccess` map to "unavailable".)*
7. **Config:** `providers.yaml` parsed with `serde_norway` (maintained serde_yaml fork); presets in code; field-wise merge. Kimi preset uses `chat-completions` (most widely used compat path for tool calls); switching to Responses/Messages is one config line and is validated live once keys exist.
8. **Record/replay tests:** fixtures in `crates/lh-models/tests/fixtures/<protocol>/<case>.sse` + expected request JSON. A tiny axum mock server serves them; tests assert both the outgoing request body (golden JSON) and the parsed event sequence. Fixtures are written from the providers' documented formats now and re-recorded from live calls (`LH_RECORD=1`) when keys are available — until then they are marked "doc-derived" in a fixture README. *(Implemented: the mock server is `lh_models::mock` behind the `mock` feature (dev-dependency only), reused by `lh-cli` tests. `LH_RECORD=1` is an ignored test (`tests/record.rs`) that sends live requests via the adapters and writes `live_<provider>_<case>.sse`, rather than a recording hook inside `Client`. Golden request bodies: `<case>.request.json`, regenerated with `LH_BLESS=1`.)*
9. **Redaction:** API key is wrapped in a `Secret` newtype whose `Debug`/`Display` print `***`; error bodies are scrubbed of the key string before being stored.
10. **Error classes (implementation notes):** one shared classifier for all three protocols: status first (401/403 auth, 402 billing, 408 timeout, 429 rate_limit, other 4xx invalid_request, 5xx/529 server), then body codes: `insufficient_quota`/`exceeded_current_quota_error` → `billing` even on 429 (retrying cannot help), context-window messages/codes → `context_length`. In-stream errors (Responses `error`/`response.failed`, Anthropic `error` event, Chat Completions `error` chunk or `finish_reason: error`) are classified by their code; numeric codes as HTTP statuses.
11. **TLS init:** `lh_models::init_tls()` installs ring once; `lh` calls it at startup. Because Cargo unifies reqwest features across the workspace, any test that builds a reqwest client (e.g. `lhd` HTTP tests) must call it too.
12. **Model lists** in presets/config are informational (shown by `lh models`); any model id is accepted in an address.

## Risks / Trade-offs

- [Doc-derived fixtures may differ from real streams] → live smoke `lh ask` per provider as soon as keys exist; re-record fixtures; keep the parser tolerant of unknown event types.
- [Anthropic-style forced tool for structured output costs tokens and may not be supported by Kimi's Messages endpoint] → covered by the live check; fallback is the Chat Completions path for Kimi.
- [keyring on Linux needs D-Bus/Secret Service] → clear "unavailable" error with `env:` hint (spec).

## Open Questions

None blocking. Live verification depends on the user adding keys.
