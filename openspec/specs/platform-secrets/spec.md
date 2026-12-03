# platform-secrets Specification

## Purpose
Stores API keys and other secrets in the operating system's secret store so they never live in config files or git.

## Requirements

### Requirement: OS secret store
Secrets SHALL be stored in the OS secret store — the macOS Keychain on macOS, the Secret Service (e.g. GNOME Keyring, KWallet) on Linux — all in one item with service name `little-helper` and account `vault` (see "Single vault item"), each secret under its account name inside it.

#### Scenario: Store and read back
- **WHEN** a secret `kimi` is stored and then read
- **THEN** the same value is returned

#### Scenario: Missing secret
- **WHEN** secret `openai` was never stored
- **THEN** reading it returns "not found", distinct from a store failure

#### Scenario: Delete
- **WHEN** secret `kimi` is deleted
- **THEN** a later read returns "not found"

### Requirement: Unavailable secret store
When the OS secret store cannot be reached (e.g. no Secret Service on a headless Linux server), operations SHALL fail with an error that says the store is unavailable and suggests the `env:<VAR>` key source instead.

#### Scenario: Headless Linux without Secret Service
- **WHEN** a secret is read on a Linux host without a running Secret Service
- **THEN** the error mentions that the secret store is unavailable and the `env:` alternative

### Requirement: Secret access timeout
Reads and writes to the OS secret store SHALL fail after a timeout (default 30 s, `LH_SECRET_TIMEOUT_S` overrides) with an error stating that the secret store is waiting for the user's approval (on macOS: a Keychain access dialog for the named program), instead of blocking indefinitely. The timed-out call SHALL not be retried automatically.

#### Scenario: Keychain dialog unanswered
- **WHEN** a secret read blocks longer than the timeout
- **THEN** the caller gets an error mentioning the Keychain approval and the program name, and a model request using that key fails with class `auth`

### Requirement: Single vault item
The vault item's value SHALL be JSON `{ "version": 1, "secrets": { <account>: <value> }, "migrated": [<account>] }`. A process SHALL read it at most once and keep the secrets in memory, zeroizing the values when they are dropped.

#### Scenario: Read once at start
- **WHEN** the vault is loaded and five secrets are then read
- **THEN** the OS store was read once and every secret lives in the one `vault` item

#### Scenario: Values zeroized
- **WHEN** a vault is dropped or wiped, or printed with `Debug`
- **THEN** its values live in zeroizing buffers, wiping forgets them, and neither `Debug` nor parse errors show a value

### Requirement: Vault writes
Every change SHALL write the whole vault item and read it back before the in-memory copy changes; a failed write or read-back SHALL leave both unchanged. Changes SHALL be serialized so concurrent writes never lose one another. An item with a newer version SHALL be refused and never overwritten.

#### Scenario: Failed write keeps the old state
- **WHEN** writing the vault fails during a change
- **THEN** the call fails and both the stored item and later reads show the old values

#### Scenario: Concurrent writes
- **WHEN** 8 threads each store 10 different secrets at the same time
- **THEN** a fresh process reads all 80 from the vault

#### Scenario: Newer vault format
- **WHEN** the item has `version: 2`
- **THEN** storing a secret fails naming the version and the item is unchanged

### Requirement: Migration from per-account items
Items that older versions stored per account (service `little-helper`, account = secret name) SHALL be moved into the vault: each read once, all written into the vault, and deleted only after the vault write was read back.

#### Scenario: Migrate per-account items
- **GIVEN** old items `telegram`, `openrouter` and `chatgpt:app_1`
- **WHEN** the daemon's store loads with those accounts
- **THEN** each old item was read once, the vault holds the three secrets with `migrated` naming them, the old items are gone, and the next start reads none of them again

#### Scenario: Failed vault write keeps the old items
- **WHEN** the vault write fails or reads back differently during migration
- **THEN** the old items still exist, and a later successful load completes the migration

### Requirement: Migration timing
The daemon SHALL migrate the accounts it knows at start (`telegram`, `keychain:` provider accounts, ChatGPT token records); any other account SHALL be looked up once per process on first use. A timeout SHALL stop the migration without retry. An old item left behind (failed delete) SHALL be reported and deleted, without being read, at the next start.

#### Scenario: Unknown account migrates on first use
- **GIVEN** an old item `calendar:acc1` not among the start accounts
- **WHEN** it is first read
- **THEN** the value comes from the vault afterwards, the old item is gone, and a missing account is looked up only once per process

#### Scenario: Timeout stops migration
- **WHEN** reading the old `openrouter` item times out during migration
- **THEN** items read before it are migrated, later ones are not read, and nothing unread is deleted

#### Scenario: Leftover old item
- **WHEN** deleting a migrated old item fails
- **THEN** the vault status lists it in `legacy_left`, and the next start deletes it without reading it
