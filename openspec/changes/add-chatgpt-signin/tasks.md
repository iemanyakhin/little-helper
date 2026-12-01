# Tasks

Prerequisite: `add-model-providers` implemented (Responses adapter, secrets, `lh models`/`lh ask`).

## 1. OAuth building blocks

- [ ] 1.1 Host id (`urn:uuid:` v4) persisted in data dir; PKCE (S256), `state`, `nonce` generators
- [ ] 1.2 OIDC discovery with fallback URLs and `LH_CHATGPT_AUTH_BASE` override
- [ ] 1.3 Authorization URL builder (first registration vs reauthorization)
- [ ] 1.4 Tests: host id stable; URL params for first sign-in and returning sign-in

## 2. Sign-in flow

- [ ] 2.1 Loopback callback listener (127.0.0.1, `/auth/callback`, 5 min timeout, result page)
- [ ] 2.2 Callback validation (state, `access_denied`, issued client id rules) and code exchange
- [ ] 2.3 ID token validation via JWKS (iss, aud, exp, nonce) and plan-scope check; subject match on reauthorization
- [ ] 2.4 Credential storage in secret store + `accounts.json` metadata; first-use confirmation flag
- [ ] 2.5 Mock OAuth server (discovery, token, JWKS with test RSA key, revocation)
- [ ] 2.6 Tests: state mismatch, consent declined, missing client id, wrong nonce, scope not granted, no tokens on disk, confirmation shown once

## 3. Token lifecycle

- [ ] 3.1 Refresh before expiry (5 min), atomic replacement, per-account mutex + file lock
- [ ] 3.2 Refresh error handling (unusable token → clear + re-login; network/5xx → keep)
- [ ] 3.3 Sign-out with revocation and retries; keep registration
- [ ] 3.4 Tests: expired access token refreshed; `refresh_token_reused`; network failure keeps credentials; revocation unreachable

## 4. Provider integration

- [ ] 4.1 `chatgpt` preset, key source `oauth:chatgpt`, `RequestPolicy` (store/stream, instructions, stripped fields), completion check
- [ ] 4.2 SIWC error-code mapping (HTTP and mid-stream `response.failed`)
- [ ] 4.3 Model catalog from `GET /v1/models` (`visibility: list`)
- [ ] 4.4 Tests: temperature dropped + store/stream forced; stream without completion; usage limit mid-stream; unsupported capability names param; catalog filtering

## 5. CLI

- [ ] 5.1 `lh login chatgpt [--new-account] [--no-browser]`, `lh logout chatgpt`, `lh accounts`
- [ ] 5.2 "Using ChatGPT plan" indicator in `lh ask`; usage-limit message with Manage usage link
- [ ] 5.3 Tests: two accounts listing/active marker; indicator on stderr

## 6. Verification

- [ ] 6.1 fmt, clippy, tests, `openspec validate --all --strict`
- [ ] 6.2 Live: sign in with the user's ChatGPT account, `lh models`, `lh ask` text + structured output; determine tool declaration format on this route and fix adapter; record fixtures
