# Design: keychain-single-item-vault

## 1. Problem

On macOS a login-keychain item has a partition list; code without a Team ID gets `cdhash:<hash>`, which changes with every build. "Always Allow" therefore lasts one build, and each build asks once per item (archived `add-daemon-secret-writes` design §2; Experiment A). The number of items grows with features. The cheapest fix without an Apple Developer Team ID: one item.

## 2. Vault format and store

- Item: service `little-helper`, account `vault`. Value: `{"version":1,"secrets":{"<account>":"<value>",…},"migrated":["<account>",…]}`. `migrated` holds names only (for doctor and for deleting leftovers).
- `VaultStore` (lh-platform) implements `SecretStore` over a backend store (production: `TimeoutStore` over `OsStore`, so each OS call still times out on its own). It is the store `secrets::select` returns for `os`; `LH_SECRET_STORE=memory` stays the plain test store (CLI tests read its file).
- In memory: `BTreeMap<String, Zeroizing<String>>`. The serialized item is built in a pre-sized zeroizing buffer; `TimeoutStore` keeps its copy of a value in a `Zeroizing` too. Best effort: intermediate buffers inside `serde_json` or the OS APIs are out of our control.
- Writes: under one mutex, clone the map, change it, `set("vault", json)`, `get("vault")`, parse and compare; only then replace the in-memory map. Any failure leaves memory and the item as they were (a Keychain item update is itself atomic). The lock serializes concurrent writers, so no change is lost.
- A newer `version` is refused for reads and writes (never overwritten by an older build).
- The daemon creates the store once and shares it (models, Telegram, calendar, secrets API) and loads it in a blocking task right after start: this read is the single Keychain approval of a new build.

## 3. Migration

- Candidates at start: `telegram`, every `keychain:` account of `providers.yaml`, `chatgpt:<client_id>` of `accounts.json`. Any other account (e.g. `calendar:<id>`) is looked up as an old item on its first use in a process; a missing item never prompts, so the lookup is free after migration.
- Order: read each candidate not in the vault (one read per old item; a `Timeout` stops the loop — no stacked dialogs), write the vault once with all found items, read it back, then delete the old items. Old items are deleted only after a successful write and read-back.
- Leftovers: if a delete fails, or a write landed but its read-back failed, the account is in `migrated`; the next start deletes its old item without reading it (a missing item costs nothing). Doctor shows leftovers.
- Cost for the user: on the first start of the new build, one dialog for the vault (it does not exist yet: none) plus one per old item; afterwards one dialog per `lh service update`.

## 4. Status and doctor

`GET /v1/secret-store` → `{ store, vault: { loaded, exists, version, items, migrated, legacy_left, error? } | null }`, computed from memory (never touches the OS store). Health lists the feature `secret_vault` with the `secrets` router, so an older service is reported as outdated by clients of this build. `lh doctor` adds a `secrets` check from that endpoint; `lh` never reads the vault itself (on macOS that would be a dialog for the `lh` build).

## 5. Signing on install/update

`lh_platform::signing::DevSigner` does what `scripts/dev-sign.sh` does: `security find-identity -p codesigning` (certificates only, no dialog), then `codesign --force --sign <sha1> --identifier dev.littlehelper.lhd --options runtime --entitlements <lhd.plist>` (the plist is embedded with `include_str!`). `lh_client::service::pin_with` signs a temporary copy next to the pinned path when `check_source` refuses the source and a signer is given; the build output is not modified. Unchanged detection uses the code hash: a signed copy of the same build has the pinned copy's cdhash (the signing time is outside the code directory), so nothing is replaced or restarted. Without the identity the refusal stays, with the `scripts/dev-cert.sh` hint; `--allow-unsigned` skips signing. The desktop app's install keeps the old behavior (no signer).

## 6. Not done

- No Team ID / separate keychain file (user decision, see the archived design §6).
- `lh` commands that read secrets locally (`lh ask`, `lh login chatgpt` without a daemon) also use the vault; on macOS they cost one dialog per `lh` build, as before (but one instead of one per item).
