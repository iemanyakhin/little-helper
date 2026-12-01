# platform-secrets Specification

## Purpose
Stores API keys and other secrets in the operating system's secret store so they never live in config files or git.

## Requirements

### Requirement: OS secret store
Secrets SHALL be stored under service name `little-helper` with an account name per secret, in the macOS Keychain on macOS and in the Secret Service (e.g. GNOME Keyring, KWallet) on Linux.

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
