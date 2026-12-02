# Tasks

## 1. Investigation

- [x] 1.1 Experiment in a temporary keychain (create with A, read with B, rebuild, read again; owner and non-owner) — design.md §2, Experiment A
- [x] 1.2 Dialog-free read of the real items' ACLs and partition lists (attributes and access only, user interaction disabled) — design.md §2, Experiment B; cause in §3 (partition list, cdhash per self-signed build; ownership irrelevant → no "adopt")

## 2. Daemon

- [x] 2.1 `lh-proto::secrets`: `SecretValue` (redacted `Debug`), `SecretWritten`, `SecretPresence`, `SecretList`, `valid_account`
- [x] 2.2 `lhd::secrets_api`: `PUT`/`DELETE /v1/secrets/{account}`, `GET /v1/secrets?account=…`; store errors → 504/503/500; account-only logs; `Telegram::secret_changed` drops the cached token; one `merge` in `Daemon::router`
- [x] 2.3 Tests (`crates/lhd/tests/secrets.rs`, `secrets_log.rs`): `store_and_delete_through_the_daemon`, `secrets_api_requires_the_token`, `invalid_account_or_empty_value`, `presence_listing_never_returns_values`, `no_value_in_logs`, `store_timeout`

## 3. CLI

- [x] 3.1 `lh-client`: `secret_set`, `secret_delete`, `secret_presence`
- [x] 3.2 `lh-cli/src/secrets.rs`: `lh secret set|delete (rm)|list` through the daemon, local fallback with a warning, no fallback on a daemon error
- [x] 3.3 `lh models` from `GET /v1/models` when the daemon runs
- [x] 3.4 Tests (`crates/lh-cli/tests/secrets.rs`): `set_goes_through_a_running_daemon`, `fallback_without_a_daemon`, `daemon_error_is_not_a_fallback`, `key_status_from_the_daemon`; existing `Set from stdin` and `Key missing for a preset` tests still pass (no daemon token in their temp homes)

## 4. Checks

- [x] 4.1 `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `openspec validate --all --strict`
- [ ] 4.2 `scripts/build-dev.sh && target/debug/lh service restart`
- [ ] 4.3 Live check (with the user; real data dir and Keychain; the service must run a dev-signed `lhd`: `codesign -dv target/debug/lhd` shows `Identifier=dev.littlehelper.lhd`):
  1. `lh secret list` → `telegram stored` (and the provider accounts) without any dialog for `lh`; the daemon may show one Keychain dialog per item for a newly built `lhd` — «Always Allow».
  2. Re-store the bot token through the daemon: `lh secret set telegram` (paste the token). Expect no dialog for `lh`; the item's partition list now holds the running `lhd`.
  3. `lh service restart` twice (no rebuild in between) → `lh telegram status` shows the bot and `Polling: running`, no dialog.
  4. Expected and not a bug: after the next `scripts/build-dev.sh` + restart, the new `lhd` build asks once per item again (design.md §3). Avoiding that needs a follow-up (pinned service binary, one item) or a Team ID.

4.1 passes on main at 7e1c8a9 (fmt, clippy -D warnings, 955 tests; openspec validate --strict).

Open after archive (2026-12-02, see docs/acceptance/2026-12-02.md «Открыто после архивации»): 4.2 (now `scripts/build-dev.sh && lh service update`, see `pin-service-binary`) and 4.3 live check of secret writes through the daemon.
