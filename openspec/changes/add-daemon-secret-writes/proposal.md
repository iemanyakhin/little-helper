## Why

`lhd` runs as a service and keeps hitting unanswered macOS Keychain dialogs after restarts with a rebuilt binary (2026-12-02 06:37Z and 08:12Z: «telegram: cannot read the bot token: the secret store did not answer within 30 s»). The investigation (design.md §2–3) found the cause: login-keychain items carry a partition list, and self-signed dev builds have no Team ID, so their partition ID is their cdhash, new on every build. Every new build of *any* program that touches an item — `lh` as much as `lhd` — needs one approval per item, whoever created it. `lh` is rebuilt constantly and writes secrets itself (`lh secret set`), which also leaves the running `lhd` unapproved for that item.

## What Changes

- **Daemon secrets API** (new capability `daemon-secrets`): `PUT /v1/secrets/{account}` (body `{value}`), `DELETE /v1/secrets/{account}`, `GET /v1/secrets?account=…` with presence only. Token-authenticated like every route; no response and no log line carries a value; store timeouts become `504 secret_store_timeout`. Writing `telegram` drops the poller's cached token.
- **`lh` goes through the daemon** when it runs: `lh secret set|delete` (alias `rm`) write through the daemon, the new `lh secret list` shows presence, and `lh models` takes key states and the ChatGPT catalog from `GET /v1/models`. Without a daemon `lh` writes the local store as before and warns.
- **No "adopt"**: re-creating items as `lhd` would not avoid a single dialog (ownership is irrelevant to partition lists).

Out of scope (design.md §5–6): routing `lh ask`, `lh models --remote` and `lh login chatgpt` through the daemon; pinning the service binary so agents' `cargo build` never changes what launchd runs; one Keychain item for all secrets; Team ID or a dedicated keychain (user decisions).

## Capabilities

### New Capabilities
- `daemon-secrets`: the secrets API of `lhd`.

### Modified Capabilities
- `cli-models`: `lh secret` writes through the daemon with a local fallback, `lh secret list`, `lh models` from the daemon.

## Impact

`lh-proto`: `secrets` module. `lhd`: `secrets_api.rs`, one `merge` in `Daemon::router`, `Telegram::secrets`/`secret_changed`. `lh-client`: `secrets.rs`. `lh-cli`: `secrets.rs` (the `lh secret` subcommands move there from `main.rs`/`models.rs`), `models.rs` reads the daemon. `lh-platform` unchanged. No new dependencies.
