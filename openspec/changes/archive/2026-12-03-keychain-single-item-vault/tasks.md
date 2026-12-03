## 1. Vault store (lh-platform)

- [x] 1.1 `secrets/vault.rs`: `VaultStore` (one item `little-helper`/`vault`, versioned JSON, read once, zeroizing values, write + read-back under one lock), `SecretStore::load` and `vault_status`; `select("os")` returns it; tests `vault_store_round_trip`, `vault_is_read_once`, `failed_write_is_atomic` («Failed write keeps the old state»), `newer_vault_format_is_not_overwritten`, `concurrent_writes_keep_every_change`, `values_are_zeroized_and_redacted`
- [x] 1.2 Migration of per-account items (start candidates and first use; delete only after read-back; leftovers deleted at next start; timeout stops); tests `migrate_per_account_items`, `migrate_unknown_account_on_first_use` («Unknown account migrates on first use»), `failed_vault_write_keeps_old_items`, `undeletable_old_item_is_reported` («Leftover old item»), `timeout_stops_migration`

## 2. Daemon and doctor

- [x] 2.1 `lhd` main: one shared store, background load with the known accounts
- [x] 2.2 `GET /v1/secret-store`, feature `secret_vault`; test `secret_store_status` (lhd/tests/secrets.rs)
- [x] 2.3 `lh doctor` `secrets` check; tests `doctor_shows_the_secret_vault`, `doctor_json_has_all_checks_and_warns_without_model_server` (check order)

## 3. Signing on service install/update

- [x] 3.1 `signing::DevSigner` (find identity, codesign with identifier, runtime, entitlements); tests `parses_find_identity_output`, `dev_signer_runs_codesign_with_fakes`
- [x] 3.2 `pin_with`/`update_with`/`install_with` sign a temporary copy; `lh service install|update` pass the system signer on macOS unless `--allow-unsigned`; test `sign_adhoc_builds_on_update`

## 4. Checks

- [x] 4.1 fmt, clippy -D warnings, `cargo test --workspace`, `openspec validate --all --strict`

## 5. User steps (not done by agents: they trigger Keychain dialogs)

- [x] 5.1 `scripts/build-dev.sh` (or plain `cargo build`), then `target/debug/lh service update`. Expect on the first start of the new `lhd`: one Keychain dialog per old item (today 3: `chatgpt:…`, `openrouter`, `telegram`) — answer "Always Allow"; the vault item is created by `lhd` without a dialog. `codesign` may ask once for the «Little Helper Dev» key if the update signs an ad-hoc build.
  - Result (2026-12-03, user, checklist §0, Air): `lh service install` → one Keychain dialog per key, «Разрешать всегда».
- [x] 5.2 `lh doctor`: `secrets` shows `3 secrets in one item little-helper/vault … migrated from old per-secret items: …` and no leftovers; Keychain Access shows only the `vault` item under `little-helper`.
  - Result (2026-12-03, user, checklist §0, Air): `lh doctor` all `ok` with the `secrets` line (keys in the vault).
- [ ] 5.3 Next rebuild + `lh service update`: exactly one dialog (the vault).
- [x] 5.4 Archive after CI is green on macOS and Linux.
  - Result (2026-12-03): accepted by the user; code on main via merged PRs (CI status not re-checked at archive time).

Open after archive (2026-12-03, see docs/acceptance/checklist-2026-12-03.md «Открыто после архивации»): 5.3 next rebuild + `lh service update` → exactly one dialog not checked; migration on the Pro (`lh service update`, up to three dialogs, then `lh doctor`) — checklist §7.
