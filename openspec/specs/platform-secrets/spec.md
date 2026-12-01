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
