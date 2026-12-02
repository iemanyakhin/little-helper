# Design: add-daemon-secret-writes

## 1. Problem

`lhd` runs as a launchd service. After a service restart with a rebuilt `lhd`, macOS shows a Keychain dialog for the `telegram` item and nobody answers it (the user is away), so the poller logs «telegram: cannot read the bot token: the secret store did not answer within 30 s» (2026-12-02 06:37:43Z and 08:12:26Z, each right after a restart with a new build). `lhd` is dev-signed (identifier `dev.littlehelper.lhd`, identity «Little Helper Dev», self-signed) precisely so that "Always Allow" survives rebuilds (spec: dev-signing).

## 2. The first model, and the experiment

Hypothesis given with the task: the `telegram` item was created by `lh` (`dev.littlehelper.lh`), so `lhd` is not its owner; "Always Allow" for a non-owner does not survive rebuilds, while items `lhd` created itself (the ChatGPT tokens) are read across rebuilds. If so, making `lhd` the only writer (and re-creating old items as `lhd`) would fix it.

**Experiment A — temporary keychain** (`security create-keychain` with a throwaway password, removed afterwards; the login keychain was not written). Two binaries from one throwaway crate (`spike-a`, `spike-b`, `security-framework` 3.7, user interaction disabled with `SecKeychainSetUserInteractionAllowed(false)` so nothing can prompt), both signed by `scripts/dev-sign.sh` with a throwaway self-signed identity created by `scripts/dev-cert.sh` in the same temp keychain (same flags as real dev builds: fixed identifier, `--options runtime`).

| Step | Result |
|------|--------|
| A1 creates `telegram`, B1 creates `chatgpt` | both OK |
| A1 reads `telegram`; B1 reads `chatgpt` (owners) | OK |
| B1 reads `telegram` (not in the ACL) | `-25293` (denied; would be a dialog with UI allowed) |
| ACL of each item | one trusted app: the creator, as its designated requirement `identifier "dev.littlehelper.spike-a" and certificate leaf = H"…"`; no partition list |
| rebuild B (new cdhash, same identity) → B2 reads `chatgpt` (owner) | OK |
| rebuild A → A2 reads `telegram` (owner) | OK |
| item with ACL [A, B1] (the state "Always Allow" for B gives in this keychain), rebuild B → B2 reads | OK |

So in a keychain created with `security create-keychain` access follows the designated requirement only and survives rebuilds for owners and non-owners alike. `security set-generic-password-partition-list` returns 0 there but writes nothing, so this keychain cannot show partition behaviour at all. The experiment does not confirm the owner model; it also cannot explain the dialogs.

**Experiment B — ACLs of the real items, read-only and dialog-free.** A throwaway tool searched service `little-helper` in the default keychain for attributes and item references only (never data) and printed `SecKeychainItemCopyAccess` → `SecAccessCopyACLList` → applications, requirements and the `ACLAuthorizationPartitionID` entry, with user interaction disabled. No value was read; nothing was written. (A first try with `security dump-keychain -a` was stopped after 15 s; it is not used again because it is not guaranteed dialog-free.)

| Item (created) | Decrypt ACL (trusted apps) | Partition list |
|---|---|---|
| `telegram` (2026-12-02 05:46Z, by `lh`) | `lhd` DR, `/usr/bin/security`, `lh` DR | `cdhash:341c7f…`, `apple-tool:`, `cdhash:9d7521…`, `cdhash:ad1b26…`, `cdhash:cf9a18…` |
| `chatgpt:oaiapp_…` (03:44Z, rewritten 07:25Z by `lhd`) | `lhd` DR, `lhd` `cdhash da01cc…` (an old ad-hoc build), `lh` `cdhash 8dd8f2…` | `cdhash:ad1b26…`, `cdhash:cf9a18…` |
| `openrouter` (2026-12-01) | `lhd` DR, `lh` DR, `lhd` cdhash, `security` | `apple-tool:` + 6 cdhashes |

DR = `identifier "dev.littlehelper.lhd" and certificate leaf = H"2e950f68…"` — the stable requirement dev signing was built for. It is already on every item.

Also observed: a self-signed certificate never gives a Team ID — a throwaway certificate with `OU=LHDEVTEAM1` still signs with `TeamIdentifier=not set` — and at the time of the check the service ran an **ad-hoc** `target/debug/lhd` (`Identifier=lhd`), because a plain `cargo build`/`cargo test` by any agent replaces the dev-signed binary at the path the launchd plist points to.

## 3. Real cause

Since macOS 10.12, items in the login keychain carry a *partition list* in addition to the trusted-application ACL. A program reads without a prompt only when it matches the ACL **and** its partition ID is on the list. Apple code gets `apple:`/`apple-tool:`, Developer ID / App Store code gets `teamid:<TEAM>`, and everything else — ad-hoc and self-signed code, which has no Team ID — gets `cdhash:<code directory hash>`, which changes with every build. "Always Allow" appends the current cdhash; creating an item puts the creator's cdhash on it.

This fits every observation: the DR entries for `lhd` are present but not sufficient; the `telegram` list grew by one `lhd` cdhash per approved build; and the ChatGPT item, written by `lhd`, carries the *same two* `lhd` cdhashes (`ad1b26…`, `cf9a18…`) that were approved on `telegram` — those builds were prompted for it too. Ownership is irrelevant: the owner's entry is a cdhash as well. Re-creating items as `lhd` ("adopt") would not stop a single dialog, so it is not built.

What can be fixed without an Apple Developer Team ID:

1. **`lh` stops touching the Keychain while the daemon runs.** `lh` is rebuilt as often as `lhd`; every direct read or write by a new `lh` build is a dialog (and a write by `lh` leaves `lhd` unapproved, so the daemon's next read is a dialog too). With the daemon doing the writing, the item is created or updated by the running `lhd`, whose cdhash is then on the list: no dialog for `lh` and none for that `lhd` build.
2. **The service must not pick up unintended builds** (ad-hoc builds from plain `cargo build`, or every rebuild): each new binary is a new cdhash and one dialog per item. This is the service-autostart part and is left to a follow-up change (§6), not built here.

The only change that makes rebuilt `lhd` builds read without any dialog is a Team ID (`teamid:` partition) — an Apple Developer account — or keeping dev secrets outside the login keychain. Both are user decisions (§6).

## 4. Daemon API

`crates/lhd/src/secrets_api.rs`, registered in `Daemon::router` behind the same token middleware as every route:

- `PUT /v1/secrets/{account}` body `{ "value": "…" }` → `200 { account, changed: true, store }`. The value is trimmed; empty → `400 invalid_request`.
- `DELETE /v1/secrets/{account}` → `200 { account, changed: <existed>, store }`.
- `GET /v1/secrets?account=a&account=b` (repeatable or comma-separated, at most 32) → `{ secrets: [{ account, present, error? }], store }`. No accounts → `400`. The value is read inside the daemon and dropped at once; the OS stores have no dialog-free enumeration API on both platforms (Linux Secret Service would need a direct D-Bus dependency), so the client names the accounts it cares about.
- Account names: 1–128 characters, no whitespace, control characters or `/` → otherwise `400 invalid_account`.
- Store errors: timeout (an unanswered approval) → `504 secret_store_timeout` with the platform hint; unavailable → `503 secret_store_unavailable`; other → `500 secret_store_error`. Store errors never contain values (`lh-platform` guarantees it).
- Logs: `secret stored` / `secret deleted` with the account name only. Values are never logged; `SecretValue`'s `Debug` prints `<redacted>`.
- The store is the daemon's (the `Telegram` config's store; `main` passes the OS store). A write or delete of `telegram` drops the poller's cached token, so a new token is used on the next poll.

`lh-platform` is unchanged: the same `SecretStore` (Keychain on macOS, Secret Service on Linux, memory in tests) is used, only from the daemon. On Linux owner and partition semantics do not exist; routing through the daemon is harmless there.

## 5. CLI

- `lh secret set <account>` / `lh secret delete|rm <account>`: when an API token is known and the daemon answers, the daemon writes. When no token exists or nothing listens, `lh` writes the local store itself and prints a warning to stderr (the daemon will ask for approval on its first read on macOS). An error answer from a running daemon (timeout, unavailable) is reported and exits 1 — no fallback, so a value is never written twice to two places.
- `lh secret list [account…] [--json]` (new): presence only, through the daemon when it runs, else the local store. Default accounts: `telegram` and every `keychain:` account in `providers.yaml`.
- `lh models` (without `--remote`): when the daemon runs, the key state and the ChatGPT catalog come from `GET /v1/models`; base URL and key source from the local `providers.yaml` (no secret involved). Without the daemon, as before.
- Not routed (deliberately): `lh ask` and `lh models <p> --remote` need the key value itself; the daemon API never returns values, and a one-shot completion endpoint in the daemon is a separate change. `lh login chatgpt` writes its token record locally (it reads it back during the flow); routing the sign-in through the daemon is also a separate change. These are developer commands; they cost one dialog per `lh` build when used.

## 6. Follow-ups (not in this change)

- **Pinned service binary** (service-autostart): `lh service install` copies a dev-signed `lhd` to a stable path in the data directory and refuses ad-hoc builds on macOS, so `cargo build`/`cargo test` by agents never change what launchd runs, and crash restarts never run a new cdhash. Dialogs then happen only on deliberate updates (one per item read).
- **One item instead of many**: storing all secrets in one Keychain item would make a deliberate update cost one dialog instead of one per item.
- **User decision**: an Apple Developer Team ID (stable `teamid:` partition — the real fix for dev builds), or a dedicated Little Helper keychain file (Experiment A: no partition list, DR-based access survives rebuilds; but its password has to live somewhere).
