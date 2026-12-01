## Context

Source of truth: OpenAI SIWC docs for open-source apps (fetched 2026-12-01): overview, sign-in, profiles-and-sessions, token-reference, models-and-inference, errors-and-recovery, preview-limitations, UI/UX guidelines. The feature is in **preview**; endpoints and constraints may change. Little Helper is local and open-source in spirit, which is the case these docs cover (paid/hosted apps need an interest form).

## Goals / Non-Goals

**Goals:** standards-compliant OAuth+PKCE with dynamic registration; tokens only in the OS secret store; robust refresh; correct request constraints and error mapping; fully testable offline.

**Non-Goals:** Codex app-server, WebSocket transport, GUI (daemon/desktop later reuse the same library), self-hosted VM credential transfer.

## Decisions

1. **Module placement:** `lh-models::auth::chatgpt` (OAuth + credential store) and provider preset `chatgpt` with key source `oauth:chatgpt`. A separate crate is not worth it until a second OAuth provider appears.
2. **Endpoints from discovery:** read `https://auth.openai.com/.well-known/openid-configuration` for `authorization_endpoint`, `token_endpoint`, `jwks_uri`, `revocation_endpoint`; fall back to documented URLs (`/api/accounts/authorize`, `/api/accounts/oauth/token`). Base URL overridable via `LH_CHATGPT_AUTH_BASE` for tests.
3. **Loopback server:** a one-shot axum/hyper listener on `127.0.0.1:1455` (first registration, as in the docs' example), any free port later; 5-minute timeout; serves a minimal HTML page "You can return to the terminal". Browser opened via `open` crate (macOS `open`, Linux `xdg-open`); URL always printed for headless use (SSH: user opens it on another machine with a port forward — documented, not automated).
4. **Storage:** one Keychain item per registration, account `chatgpt:<client_id>`, value = JSON token record (≈3–4 KB, within Keychain limits). Metadata in `config/accounts.json` (no tokens). Host id in `data/host_id`. Linux without Secret Service: fail with the `platform-secrets` "unavailable" error (no plaintext fallback in this change — safer default; revisit for headless servers).
5. **JWT validation:** `jsonwebtoken` with RS256 keys from JWKS (cached in memory, refetched on unknown `kid`). Validate `iss`, `aud`, `exp` (60 s leeway), `nonce`.
6. **Refresh serialization:** in-process `tokio::sync::Mutex` per account plus an advisory file lock (`fs4`) on `data/locks/chatgpt-<client_id>.lock`, so CLI and the future daemon don't race the rotating refresh token.
7. **Request constraints** implemented as a `RequestPolicy` hook in the Responses adapter (strip fields, force `store/stream`, map system → `instructions`), enabled by provider flag `siwc: true`. Keeps the adapter generic.
8. **Tools:** docs say function/custom tools must be "grouped in namespaces or supplied through `additional_tools` input items" — exact wire shape unclear. Plain text and structured output work first; tool calling for `chatgpt` is verified live and adjusted in a follow-up task (tracked below), with `subscription_sharing_unsupported_capability` surfaced clearly meanwhile.
9. **Testing:** a mock OAuth server (axum) with discovery, token, revocation and JWKS endpoints signing ID tokens with a test RSA key; tests drive the flow by calling the loopback callback directly (no browser) — `lh login chatgpt --no-browser` prints the URL, the test parses it and posts the redirect. In-memory secret store via the same switch as `add-model-providers`.

## Risks / Trade-offs

- [Preview API changes] → endpoints via discovery, error codes table in one place, live smoke test command documented.
- [Plus plan 5-hour limit shared across apps] → clear `rate_limit` message with Manage usage link; no retries on usage limit.
- [Port 1455 busy on first registration] → docs show 1455 only as an example; use any free port and keep it identical within the attempt.
- [Tool-call shape on this route unknown] → explicit follow-up task with live verification.

## Open Questions

- Exact tool declaration format on the SIWC route (namespaces / `additional_tools`) — resolve with a live call after implementation.
