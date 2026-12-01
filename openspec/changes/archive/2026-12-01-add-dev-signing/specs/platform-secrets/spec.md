## ADDED Requirements

### Requirement: Secret access timeout
Reads and writes to the OS secret store SHALL fail after a timeout (default 30 s, `LH_SECRET_TIMEOUT_S` overrides) with an error stating that the secret store is waiting for the user's approval (on macOS: a Keychain access dialog for the named program), instead of blocking indefinitely. The timed-out call SHALL not be retried automatically.

#### Scenario: Keychain dialog unanswered
- **WHEN** a secret read blocks longer than the timeout
- **THEN** the caller gets an error mentioning the Keychain approval and the program name, and a model request using that key fails with class `auth`
