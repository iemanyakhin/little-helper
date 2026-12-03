# daemon-secrets Specification

## Purpose
Secret writes and presence checks through the daemon, so the CLI never touches the OS secret store directly while the service runs and secret values never leave the daemon.

## Requirements

### Requirement: Secret writes through the daemon
The daemon SHALL store a secret on `PUT /v1/secrets/{account}` with body `{ "value": "…" }` (trimmed; empty is refused with `400`) and delete it on `DELETE /v1/secrets/{account}`, both in its own secret store, answering `{ account, changed, store }` where `changed` tells for a delete whether the secret existed. Account names SHALL be 1–128 characters without whitespace, control characters or `/` (`400 invalid_account` otherwise). Like every route these require the API token.

#### Scenario: Store and delete through the daemon
- **WHEN** a client with the token sends `PUT /v1/secrets/kimi` with `{"value": "sk-test"}` and then `DELETE /v1/secrets/kimi` twice
- **THEN** the daemon's store held `sk-test` after the `PUT`, the first `DELETE` answers `changed: true`, the second `changed: false`, and the store no longer has `kimi`

#### Scenario: Secrets API requires the token
- **WHEN** a client without the token sends `PUT /v1/secrets/kimi` or `GET /v1/secrets?account=kimi`
- **THEN** the answer is `401` and the store is unchanged

#### Scenario: Invalid account or empty value
- **WHEN** a client sends `PUT /v1/secrets/a%20b` or `PUT /v1/secrets/kimi` with an empty value
- **THEN** the answer is `400` and nothing is stored

### Requirement: Presence only
`GET /v1/secrets?account=<a>[&account=<b>…]` SHALL answer `{ secrets: [{ account, present, error? }], store }` for the named accounts (at most 32; none is `400`). No response of the secrets API SHALL contain a secret value.

#### Scenario: Presence listing never returns values
- **GIVEN** the daemon's store holds `kimi` = `sk-test`
- **WHEN** a client asks `GET /v1/secrets?account=kimi&account=openai`
- **THEN** `kimi` is `present: true`, `openai` is `present: false`, and the response body does not contain `sk-test`

### Requirement: Secret store failures and privacy
A store call that does not answer in time (an unanswered approval dialog) SHALL be answered `504` with code `secret_store_timeout` and the platform hint; an unavailable store `503 secret_store_unavailable`. The daemon SHALL log writes and deletes with the account name only and SHALL never log a value. A write or delete of `telegram` SHALL make the Telegram poller read the token again.

#### Scenario: No value in logs
- **WHEN** a client stores `kimi` = `sk-log-canary` through the daemon with logging at `debug`
- **THEN** the log has a `secret stored` line naming `kimi` and no line contains `sk-log-canary`

#### Scenario: Store timeout
- **WHEN** the daemon's store does not answer within its timeout during a `PUT`
- **THEN** the answer is `504` with code `secret_store_timeout`

### Requirement: Secret store status
`GET /v1/secret-store` SHALL answer `{ store, vault }` where `vault` is `null` for a store that is not a vault and otherwise `{ loaded, exists, version, items, migrated, legacy_left, error? }`, computed without touching the OS store and never containing a secret value. Like every route it requires the API token. The health feature list SHALL include `secret_vault` with the secrets routes.

#### Scenario: Secret store status
- **GIVEN** the daemon's store is a vault that migrated an old `telegram` item
- **WHEN** a client with the token sends `GET /v1/secret-store`
- **THEN** the answer shows `loaded`, `exists`, `version: 1`, `items: 1`, `migrated: ["telegram"]` and not the token value; a memory store answers `vault: null`; without the token the answer is `401`
