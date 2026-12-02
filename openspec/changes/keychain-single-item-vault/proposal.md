## Why

Self-signed (and ad-hoc) macOS builds have no Team ID, so a login-keychain item's partition list records the build's `cdhash`: every new `lhd` build asks once **per item** (see archived `add-daemon-secret-writes` design §2). With three items today (ChatGPT tokens, OpenRouter key, Telegram token) and more coming, each deliberate `lh service update` costs several dialogs. In addition, `lh service update` refuses a plain `cargo build` `lhd` even when the local signing identity exists, so the user has to remember `scripts/build-dev.sh`.

## What Changes

- **One vault item** (`platform-secrets`): all secrets live in one generic password, service `little-helper`, account `vault`, value a versioned JSON map account → secret. The daemon reads it once at start into memory (values zeroized on drop) and writes the whole item on each change, reading it back before the in-memory copy changes. Linux Secret Service uses the same single-item model.
- **Migration**: old per-account items are read once (on macOS: at most one dialog per old item, this one time), written into the vault, and deleted only after the vault write was read back. Known accounts (telegram, `keychain:` providers, ChatGPT records) migrate at daemon start; others (CalDAV passwords) on first use.
- **Status** (`daemon-secrets`): `GET /v1/secret-store` reports the vault state (items, migrated accounts, leftovers, error), never values; health feature `secret_vault`.
- **Doctor** (`cli-doctor`): a `secrets` check shows the vault state from the daemon (`lh` never reads the Keychain for it).
- **Service update signs** (`service-autostart`): on macOS an ad-hoc/unsigned source is signed (a copy, like `scripts/dev-sign.sh`) when the «Little Helper Dev» identity exists; without it the update is still refused unless `--allow-unsigned`.

## Capabilities

### Modified Capabilities
- `platform-secrets`: single vault item, migration, read once, zeroize.
- `daemon-secrets`: secret store status endpoint.
- `service-autostart`: sign ad-hoc builds on install/update.
- `cli-doctor`: secret vault check.

## Impact

`crates/lh-platform/src/secrets.rs`, `secrets/vault.rs` (new), `signing.rs` (`DevSigner`); `crates/lh-client/src/service.rs` (`pin_with`, `update_with`, `install_with`), `secrets.rs`; `crates/lh-cli/src/service.rs`, `main.rs`, `doctor.rs`; `crates/lhd/src/main.rs` (one shared store, load at start), `secrets_api.rs`, `lib.rs`; `crates/lh-proto/src/secrets.rs`, `compat.rs`. New dependency: `zeroize` (already in the lock file).
