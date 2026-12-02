## ADDED Requirements

### Requirement: Secret store status
`GET /v1/secret-store` SHALL answer `{ store, vault }` where `vault` is `null` for a store that is not a vault and otherwise `{ loaded, exists, version, items, migrated, legacy_left, error? }`, computed without touching the OS store and never containing a secret value. Like every route it requires the API token. The health feature list SHALL include `secret_vault` with the secrets routes.

#### Scenario: Secret store status
- **GIVEN** the daemon's store is a vault that migrated an old `telegram` item
- **WHEN** a client with the token sends `GET /v1/secret-store`
- **THEN** the answer shows `loaded`, `exists`, `version: 1`, `items: 1`, `migrated: ["telegram"]` and not the token value; a memory store answers `vault: null`; without the token the answer is `401`
