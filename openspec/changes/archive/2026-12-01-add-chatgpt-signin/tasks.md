# Tasks

Prerequisite: `add-model-providers` implemented (Responses adapter, secrets, `lh models`/`lh ask`).

## 1. OAuth building blocks

- [x] 1.1 Host id (`urn:uuid:` v4) persisted in data dir; PKCE (S256), `state`, `nonce` generators
- [x] 1.2 OIDC discovery with fallback URLs and `LH_CHATGPT_AUTH_BASE` override
- [x] 1.3 Authorization URL builder (first registration vs reauthorization)
- [x] 1.4 Tests: host id stable; URL params for first sign-in and returning sign-in

## 2. Sign-in flow

- [x] 2.1 Loopback callback listener (127.0.0.1, `/auth/callback`, 5 min timeout, result page)
- [x] 2.2 Callback validation (state, `access_denied`, issued client id rules) and code exchange
- [x] 2.3 ID token validation via JWKS (iss, aud, exp, nonce) and plan-scope check; subject match on reauthorization
- [x] 2.4 Credential storage in secret store + `accounts.json` metadata; first-use confirmation flag
- [x] 2.5 Mock OAuth server (discovery, token, JWKS with test RSA key, revocation)
- [x] 2.6 Tests: state mismatch, consent declined, missing client id, wrong nonce, scope not granted, no tokens on disk, confirmation shown once

## 3. Token lifecycle

- [x] 3.1 Refresh before expiry (5 min), atomic replacement, per-account mutex + file lock
- [x] 3.2 Refresh error handling (unusable token → clear + re-login; network/5xx → keep)
- [x] 3.3 Sign-out with revocation and retries; keep registration
- [x] 3.4 Tests: expired access token refreshed; `refresh_token_reused`; network failure keeps credentials; revocation unreachable

## 4. Provider integration

- [x] 4.1 `chatgpt` preset, key source `oauth:chatgpt`, `RequestPolicy` (store/stream, instructions, stripped fields), completion check
- [x] 4.2 SIWC error-code mapping (HTTP and mid-stream `response.failed`)
- [x] 4.3 Model catalog from `GET /v1/models` (`visibility: list`)
- [x] 4.4 Tests: temperature dropped + store/stream forced; stream without completion; usage limit mid-stream; unsupported capability names param; catalog filtering

## 5. CLI

- [x] 5.1 `lh login chatgpt [--new-account] [--no-browser]`, `lh logout chatgpt`, `lh accounts`
- [x] 5.2 "Using ChatGPT plan" indicator in `lh ask`; usage-limit message with Manage usage link
- [x] 5.3 Tests: two accounts listing/active marker; indicator on stderr

## 6. Verification

- [x] 6.1 fmt, clippy, tests, `openspec validate --all --strict`
- [x] 6.2 Live: sign in with the user's ChatGPT account, `lh models`, `lh ask` text + structured output; determine tool declaration format on this route and fix adapter; record fixtures
  - 2026-12-01: user signed in (plan usage enabled); `lh models` lists 10 account models (e.g. `chatgpt/gpt-6.2-sol`, `chatgpt/gpt-6-luna`); `lh ask -m chatgpt/gpt-6-luna` text and `--json-schema` OK with the "Using ChatGPT plan" indicator.
  - First live call failed with 400 "Unsupported content type" — duplicate `content-type` header; fixed in lh-models client (see add-model-providers 6.2).
  - Tool declaration: plain top-level Responses function tools (`{"type":"function","name",...}`) work on this route (live: `time_now` called with `{"tz":"Europe/Moscow"}`); no namespace/`additional_tools` wrapping needed. SIWC fixtures not recorded (the recorder covers key-based providers only).
