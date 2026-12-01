# chatgpt-signin Specification

## Purpose
Lets the user power Little Helper with their own ChatGPT plan through OpenAI's official "Sign in with ChatGPT" flow for open-source local apps, with safe credential handling and clear usage-limit behavior.

## Requirements

### Requirement: Stable host identity
Each Little Helper installation SHALL generate once and persist a host identifier of the form `urn:uuid:<uuidv4>` in its data directory and send it as `ext_agent_host_id` on every authorization request from that host. The value SHALL NOT be derived from user data.

#### Scenario: Reused across sign-ins
- **WHEN** the user signs in twice on the same machine
- **THEN** both authorization requests carry the same `ext_agent_host_id`

### Requirement: Authorization request
`lh login chatgpt` SHALL start a loopback listener on `127.0.0.1` (path `/auth/callback`), generate a fresh `state`, `nonce` and PKCE verifier (S256), and open the system browser at the authorization endpoint with `response_type=code`, scopes `openid profile email offline_access resource.invoke chatgpt.tokens.use.direct` and `resource=https://api.openai.com/v1`. The URL SHALL also be printed for manual opening, without `id_token_hint`.

#### Scenario: Printed URL
- **WHEN** the user runs `lh login chatgpt --no-browser`
- **THEN** the authorization URL is printed and the listener waits for the callback

### Requirement: Registration vs reauthorization parameters
First registration SHALL use `client_id=dynamic_agent_client` with `agent_name_hint=Little Helper`. Reauthorization SHALL use the saved issued client ID, omit `agent_name_hint`, and send the retained ID token as `id_token_hint`.

#### Scenario: First sign-in
- **WHEN** no registration exists and the user runs `lh login chatgpt`
- **THEN** the authorization URL contains `client_id=dynamic_agent_client`, `agent_name_hint=Little%20Helper`, the host id, a `code_challenge` with method `S256`, and `redirect_uri=http://127.0.0.1:<port>/auth/callback`

#### Scenario: Returning sign-in
- **WHEN** a registration with issued client ID `oaiapp_x` exists
- **THEN** the authorization URL uses `client_id=oaiapp_x`, includes `id_token_hint`, and has no `agent_name_hint`

### Requirement: Callback handling and code exchange
The callback SHALL be accepted only when `state` matches the pending attempt. On `error=access_denied` the attempt SHALL stop without a code exchange. A first registration SHALL require an issued `client_id` in the callback; a reauthorization callback carrying a different `client_id` SHALL be rejected. The code SHALL be exchanged at the token endpoint with the issued client ID, the code verifier, the identical redirect URI and the resource, without a client secret.

#### Scenario: State mismatch
- **WHEN** the callback's `state` differs from the pending attempt
- **THEN** the sign-in fails, no code exchange happens, and the browser page says the attempt was rejected

#### Scenario: Consent declined
- **WHEN** the callback contains `error=access_denied`
- **THEN** the CLI reports that ChatGPT plan use was not authorized and exits with status 1

#### Scenario: Missing issued client id on registration
- **WHEN** a first-registration callback has `code` and `state` but no `client_id`
- **THEN** registration is reported incomplete and nothing is stored

### Requirement: Token validation
The ID token SHALL be validated against the provider's published JWKS (signature), issuer `https://auth.openai.com`, audience equal to the issued client ID, expiry, and the attempt's nonce. ChatGPT plan usage SHALL be enabled only if the granted scopes include `chatgpt.tokens.use.direct`; otherwise the sign-in is kept but plan usage is marked disabled and no inference is attempted. On reauthorization the validated subject SHALL match the saved account before credentials are replaced.

#### Scenario: Wrong nonce
- **WHEN** the ID token's nonce differs from the attempt's nonce
- **THEN** sign-in fails and nothing is stored

#### Scenario: Plan scope not granted
- **WHEN** the token response lacks `chatgpt.tokens.use.direct`
- **THEN** `lh accounts` shows the account with "plan usage: disabled" and `lh ask -m chatgpt/...` fails with an `auth` error explaining how to enable it

### Requirement: Credential storage
Per registration, the issued client ID, validated subject and email, ID token, access token, refresh token, expiry and granted scopes SHALL be stored in the OS secret store (service `little-helper`), never in plain config files, logs or git. Non-secret registration metadata (label, email, client ID, subject, plan-usage flag) MAY be stored in the config directory. Authorization URLs containing `id_token_hint` SHALL NOT be logged.

#### Scenario: No tokens on disk
- **WHEN** sign-in completes
- **THEN** no file under the Little Helper config, data or cache directories contains the access, refresh or ID token

### Requirement: First-use confirmation
After the first successful sign-in with plan usage enabled, the CLI SHALL print once: "You're using your ChatGPT plan" with a note that eligible requests in Little Helper use the ChatGPT plan and a "Manage usage" link to `https://chatgpt.com/settings/usage`.

#### Scenario: Shown only once
- **WHEN** the same account signs in a second time
- **THEN** the confirmation is not printed again

### Requirement: Token refresh
Before a request, an access token expiring within 5 minutes SHALL be refreshed with `grant_type=refresh_token`, the issued client ID, the saved refresh token and the resource. The new access token, expiry, scopes and replacement refresh token SHALL be stored together. Concurrent refreshes for the same account SHALL be serialized.

#### Scenario: Expired access token
- **WHEN** the stored access token expired and a request is made
- **THEN** a refresh happens first, the replacement refresh token is stored, and the request succeeds

### Requirement: Refresh failures
Refresh errors `invalid_grant`, `invalid_refresh_token`, `token_expired`, `refresh_token_expired`, `refresh_token_invalidated` or `refresh_token_reused` SHALL clear the unusable tokens and require `lh login chatgpt`. Temporary network or 5xx failures SHALL NOT erase credentials.

#### Scenario: Refresh token reused
- **WHEN** refresh returns `refresh_token_reused`
- **THEN** the tokens are cleared, the request fails with `auth`, and the message tells the user to run `lh login chatgpt`

#### Scenario: Network failure during refresh
- **WHEN** refresh fails with a connection error
- **THEN** credentials are kept and the request fails with `network`

### Requirement: Sign-out
`lh logout chatgpt` SHALL revoke the refresh token at the revocation endpoint from OpenAI's OpenID configuration (retrying network/5xx with backoff), then clear the account's tokens while keeping its registration (client ID and host ID) for later sign-in. If revocation cannot be confirmed, tokens SHALL still be cleared and the user told to disconnect the app in ChatGPT settings.

#### Scenario: Revocation unreachable
- **WHEN** the revocation endpoint is unreachable after retries
- **THEN** local tokens are cleared and the output says remote revocation was not confirmed

### Requirement: Plan-usage inference constraints
Requests to the `chatgpt` provider SHALL go to `POST https://api.openai.com/v1/responses` with the access token as bearer, `store: false`, `stream: true`, full history in `input` and the system prompt as `instructions`. Input items with role `system` SHALL be sent as `developer` messages.

#### Scenario: Store and stream forced
- **WHEN** a caller passes `store: true` and `stream: false` as provider-specific extras on a `chatgpt/...` request with a system prompt
- **THEN** the outgoing body contains `"store": false`, `"stream": true` and the system prompt as `instructions`

### Requirement: Unsupported request fields
Requests to the `chatgpt` provider SHALL omit every field OpenAI lists as unsupported on this route: `previous_response_id`, `background`, `conversation`, `max_output_tokens`, `max_tool_calls`, `metadata`, `moderation`, `multi_agent`, `prompt`, `prompt_cache_retention`, `safety_identifier`, `temperature`, `top_logprobs`, `top_p`, `truncation` and `user`.

#### Scenario: Temperature dropped
- **WHEN** a caller sets `temperature: 0.2` on a `chatgpt/...` request
- **THEN** the outgoing body has no `temperature` field and contains `"store": false` and `"stream": true`

### Requirement: Completion required
A `chatgpt` response SHALL count as successful only after `response.completed`; `response.failed`, `response.incomplete` or a stream ending without completion SHALL produce an error.

#### Scenario: Stream ends without completion
- **WHEN** the stream closes after text deltas but before `response.completed`
- **THEN** the caller receives a `network` error event after the deltas

### Requirement: Account model catalog
`lh models` SHALL list the `chatgpt` provider's models from `GET /v1/models` for the signed-in account, keeping only entries with `visibility: "list"`, in server order, showing `display_name` and using `slug` as the model id.

#### Scenario: Catalog shown
- **WHEN** the account is signed in and the user runs `lh models`
- **THEN** the `chatgpt` section lists the account's visible models by display name and slug

### Requirement: Plan-usage error handling
SIWC usage errors SHALL be classified as: `subscription_sharing_usage_limit_exceeded` → `rate_limit`, never retried, message "Usage limit reached" with the "Manage usage" link; `subscription_sharing_usage_unavailable` and `subscription_sharing_user_unavailable` → `server`, retried with backoff. The same applies when they arrive as `response.failed` mid-stream.

#### Scenario: Usage temporarily unavailable
- **WHEN** the API answers 503 with `subscription_sharing_usage_unavailable` once and then succeeds
- **THEN** the caller receives the successful stream

#### Scenario: Usage limit mid-stream
- **WHEN** a stream emits text and then `response.failed` with code `subscription_sharing_usage_limit_exceeded`
- **THEN** the caller gets the text, then a `rate_limit` error whose message includes `https://chatgpt.com/settings/usage`, and no retry is attempted

### Requirement: Plan-usage request errors
`subscription_sharing_user_not_eligible` and `subscription_sharing_invalid_user` SHALL map to `auth`; `subscription_sharing_unsupported_capability` to `invalid_request` naming `error.param`; `subscription_sharing_route_not_supported` and `chatpass_v2_*` to `invalid_request`. None of these SHALL be retried.

#### Scenario: Unsupported capability
- **WHEN** the API answers 400 with `subscription_sharing_unsupported_capability` and `error.param = "tools"`
- **THEN** the error is `invalid_request` and its message names `tools`

### Requirement: Plan-usage indicator
`lh ask` with a `chatgpt/...` model SHALL print "Using ChatGPT plan" to stderr before streaming.

#### Scenario: Indicator shown
- **WHEN** the user runs `lh ask -m chatgpt/<model> "hi"`
- **THEN** stderr contains "Using ChatGPT plan"

### Requirement: Accounts listing
`lh accounts` SHALL list ChatGPT registrations with label, email, plan-usage state (enabled/disabled/signed out) and which one is active; `lh login chatgpt --new-account` SHALL register an additional account without affecting existing ones.

#### Scenario: Two accounts
- **WHEN** two accounts are registered and the second was used last
- **THEN** `lh accounts` lists both and marks the second as active
