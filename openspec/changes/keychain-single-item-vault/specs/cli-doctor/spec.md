## ADDED Requirements

### Requirement: Doctor secret vault check
`lh doctor` SHALL include a `secrets` check built from the daemon's `GET /v1/secret-store` (never by reading the OS store from `lh`), listed last after `signing`: `ok` with the number of secrets in the one vault item and which old per-secret items were migrated (or that none were); `warn` when the vault could not be read or old items are left; `ok` with "unknown" and the reason when the daemon is not running or predates the vault.

#### Scenario: Doctor shows the secret vault
- **WHEN** the daemon reports a vault with 3 secrets migrated from `chatgpt:app`, `openrouter` and `telegram`, then one with a leftover `telegram` item, then a read error, then no daemon
- **THEN** the check is `ok` naming 3 secrets in `little-helper`/`vault` and the migrated accounts, then `warn` naming the leftover, then `warn`, then `ok` with "unknown"
