## Why

The user has a personal ChatGPT subscription and no OpenAI API key. OpenAI's "Sign in with ChatGPT" (SIWC) lets open-source, locally hosted apps send Responses API requests billed to the user's ChatGPT plan (preview; docs: developers.openai.com/siwc/token-sharing-open-source). This gives Little Helper OpenAI models, including Codex models, without separate API billing and without reusing another app's credentials (e.g. `~/.codex/auth.json`, which we must not touch).

## What Changes

- OAuth 2.0 authorization-code flow with PKCE against `auth.openai.com`, dynamic client registration (`client_id=dynamic_agent_client`, `agent_name_hint="Little Helper"`), stable per-host `ext_agent_host_id`, loopback callback on `127.0.0.1`.
- ID-token validation (JWKS signature, issuer, audience, expiry, nonce) and plan-permission check (`chatgpt.tokens.use.direct` scope).
- Credential storage in the OS secret store; token refresh (rotating refresh tokens, serialized); sign-out with revocation.
- New provider preset `chatgpt`: Responses protocol at `https://api.openai.com/v1` authenticated with the OAuth access token, with SIWC request constraints applied (`store:false`, `stream:true`, no unsupported fields, system prompt as `instructions`) and SIWC error codes mapped to error classes.
- Account-specific model catalog from `GET /v1/models`.
- CLI: `lh login chatgpt`, `lh logout chatgpt`, `lh accounts`; `lh models` and `lh ask` work with `chatgpt/<model>`; plan-usage notices and "Manage usage" link per OpenAI UX guidelines.

Out of scope: Codex app-server integration, desktop UI (the same flows are exposed later via the daemon), multiple simultaneous hosts transfer (self-hosted VM flow), WebSocket transport.

## Capabilities

### New Capabilities
- `chatgpt-signin`: sign-in, credential lifecycle, plan-usage inference constraints and error handling for the `chatgpt` provider, and the related CLI commands.

### Modified Capabilities
None (builds on `model-providers` from `add-model-providers`, which must land first).

## Impact

Depends on `add-model-providers` (Responses adapter, secrets, CLI). New direct deps (all already in the build tree): `ring` (PKCE digest, RNG, RS256 verification), `base64`, `url`. Touches `lh-models` (key source `oauth:chatgpt`, SIWC request policy in `protocol::siwc`), new module `lh-models::auth::chatgpt`, `lh-platform::browser`, `lh-cli`.
