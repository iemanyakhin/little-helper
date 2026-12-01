## Context

Source of truth: OpenAI SIWC docs for open-source apps (fetched 2026-12-01): overview, sign-in, profiles-and-sessions, token-reference, models-and-inference, errors-and-recovery, preview-limitations, UI/UX guidelines. The feature is in **preview**; endpoints and constraints may change. Little Helper is local and open-source in spirit, which is the case these docs cover (paid/hosted apps need an interest form).

## Goals / Non-Goals

**Goals:** standards-compliant OAuth+PKCE with dynamic registration; tokens only in the OS secret store; robust refresh; correct request constraints and error mapping; fully testable offline.

**Non-Goals:** Codex app-server, WebSocket transport, GUI (daemon/desktop later reuse the same library), self-hosted VM credential transfer.

## Decisions

1. **Module placement:** `lh-models::auth::chatgpt` (OAuth + credential store) and provider preset `chatgpt` with key source `oauth:chatgpt`. A separate crate is not worth it until a second OAuth provider appears.
2. **Endpoints from discovery:** read `https://auth.openai.com/.well-known/openid-configuration` for `authorization_endpoint`, `token_endpoint`, `jwks_uri`, `revocation_endpoint`; fall back to documented URLs (`/api/accounts/authorize`, `/api/accounts/oauth/token`, plus `/.well-known/jwks.json` and `/api/accounts/oauth/revoke` as published by the live discovery document on 2026-12-01). Base URL overridable via `LH_CHATGPT_AUTH_BASE` for tests.
3. **Loopback server:** a one-shot listener (plain `tokio` TCP + a minimal `GET` parser, no extra HTTP stack) on `127.0.0.1:1455` when free, otherwise any free port (the docs allow only the port to vary); `LH_CHATGPT_CALLBACK_PORT` overrides it (tests use `0`). 5-minute timeout; serves a minimal HTML result page. Browser opened via `lh-platform::browser` (macOS `open`, Linux `xdg-open`); URL always printed for headless use (SSH: user opens it on another machine with a port forward — documented, not automated).
4. **Storage:** one Keychain item per registration, account `chatgpt:<client_id>`, value = JSON token record (≈3–4 KB, within Keychain limits). Metadata in `config/accounts.json` (no tokens). Host id in `data/host_id`. Linux without Secret Service: fail with the `platform-secrets` "unavailable" error (no plaintext fallback in this change — safer default; revisit for headless servers).
5. **JWT validation:** RS256 verified with `ring` (already in the tree through rustls) against the JWKS key with the token's `kid`; no JWT crate. The JWKS is fetched once per sign-in (ID tokens are validated only at sign-in), so no cache. Validate `iss` (the discovery `issuer`, `https://auth.openai.com` in production), `aud`, `exp` (60 s leeway), `nonce`, non-empty `sub`.
6. **Refresh serialization:** one in-process `tokio::sync::Mutex` (covers every account; refreshes are rare) plus an advisory file lock (`std::fs::File::lock`, stable since Rust 1.89, instead of `fs4`) on `data/locks/chatgpt-<client_id>.lock`, so CLI and the future daemon don't race the rotating refresh token.
7. **Request constraints** live in `lh-models::protocol::siwc` and are applied by the client to providers with `ProviderConfig::siwc = true`: `apply_policy` on the built body (strip every unsupported field from the docs' preview-limitations list, force `store: false`/`stream: true`, system prompt stays in `instructions`, any `system`-role input item becomes `developer`), a `CompletionRequired` wrapper around the Responses stream parser, and a SIWC-aware HTTP error classifier. The Responses adapter itself stays generic.
8. **Tools:** docs say function/custom tools must be "grouped in namespaces or supplied through `additional_tools` input items" — exact wire shape unclear. Plain text and structured output work first; tool calling for `chatgpt` is verified live and adjusted in a follow-up task (tracked below), with `subscription_sharing_unsupported_capability` surfaced clearly meanwhile.
9. **Testing:** a mock OAuth server (axum) with discovery, token, revocation and JWKS endpoints signing ID tokens with a test RSA key; tests drive the flow by calling the loopback callback directly (no browser) — `lh login chatgpt --no-browser` prints the URL, the test parses it and posts the redirect. In-memory secret store via the same switch as `add-model-providers`.

## Risks / Trade-offs

- [Preview API changes] → endpoints via discovery, error codes table in one place, live smoke test command documented.
- [Plus plan 5-hour limit shared across apps] → clear `rate_limit` message with Manage usage link; no retries on usage limit.
- [Port 1455 busy on first registration] → docs show 1455 only as an example; use any free port and keep it identical within the attempt.
- [Tool-call shape on this route unknown] → explicit follow-up task with live verification.

## Open Questions

- ~~Exact tool declaration format on the SIWC route~~ — resolved 2026-12-01: plain top-level function tools work (live check with `time_now`).

## Implementation notes and deviations (2026-12-01)

Recorded while implementing; the OpenAI docs (fetched 2026-12-01) win over the original plan.

- **Credential storage vs. the docs' "local file":** the docs' example stores a JSON record in a `0600` file; their security section asks for "protected local … runtime storage". We keep the record (same fields as the docs' example, plus `expires_at`) in the OS secret store as specified, which is the stricter reading. Files we write (`accounts.json`, `host_id`) are written atomically with `0600`.
- **Host id:** `urn:uuid:<v4>` (supported by the docs; the RFC 9278 JWK-thumbprint form is only recommended and needs a key pair we don't otherwise have).
- **Unsupported request fields:** the docs list more than the spec's original list: `background`, `conversation`, `max_output_tokens`, `max_tool_calls`, `metadata`, `moderation`, `multi_agent`, `prompt`, `prompt_cache_retention`, `safety_identifier`, `temperature`, `top_logprobs`, `top_p`, `truncation`, `user`, and `previous_response_id` over HTTP. All are stripped (also from `ChatRequest::extra`). Explicit `system` input items are rejected by the route, so they are sent as `developer`.
- **Printed URL never contains `id_token_hint`:** the browser gets the full URL; stdout gets the same request without the hint (docs: redact URLs with the hint from logs). With `--no-browser` on a returning sign-in the user therefore sees the account selector once; `login_hint` (saved email) is still sent.
- **After sign-out** the token record is deleted, so the next sign-in sends no `id_token_hint` (docs: "Omit it after signing out"), but keeps the issued client id and host id.
- **Unusable refresh token** (`invalid_grant`, `invalid_refresh_token`, `token_expired`, `refresh_token_expired`, `refresh_token_invalidated`, `refresh_token_reused`): access and refresh tokens are cleared, the ID token is kept as a hint, the account shows "signed out". `invalid_client` keeps credentials and tells the user to register again (`--new-account`).
- **Plan usage not granted:** the account is kept with "plan usage: disabled"; the next `lh login chatgpt` for it adds `prompt=consent` (docs: `force_reconsent=true` only after OpenAI confirms deployment for the integration).
- **Errors before a stream:** direct-admission bodies `{"detail": "..."}` are classified by status (401/403 → `auth`, 503 → `server`), and `x-request-id` is kept in the message (docs: preserve the request id). `response.incomplete` is a `server` error (docs: only `response.completed` is success). Usage-limit and request errors carry a `no_retry` flag on `ModelError` so a retryable class (`rate_limit`) is still not retried.
- **First-use confirmation** is shown once per installation (`plan_notice_shown` in `accounts.json`), matching the UX guideline "only the first time a user signs in to your app".
- **Accounts:** `lh login chatgpt --account <label|client id>` signs in to a saved registration and makes it active (the docs' account picker); labels are the email, made unique as `email (2)`.
- **Dependencies:** instead of `jsonwebtoken`, `sha2`, `rand`, `uuid`, `open`, `fs4`: `ring` (PKCE digest, RNG, RS256; already compiled for rustls), `base64` and `url` (already in the tree), and `std` for file locks and process spawning. Test RSA key: `crates/lh-models/src/mock/test-rsa-key.pk8` (test-only, generated for the mock).
