## MODIFIED Requirements

### Requirement: Store a secret
`lh secret set <account>` SHALL read the value from a hidden terminal prompt, or from stdin when stdin is not a terminal, and store it; `lh secret delete <account>` (alias `rm`) SHALL remove it. The value SHALL NOT be accepted as a command-line argument. When the daemon runs (an API token is known and the daemon answers), `lh` SHALL send the write to the daemon (`PUT`/`DELETE /v1/secrets/{account}`) and SHALL NOT open the secret store itself; an error answer from the daemon SHALL exit with status 1 without a local write. When the daemon is not running, `lh` SHALL write the OS secret store directly and print a warning to stderr. `lh secret list [account…] [--json]` SHALL print whether each account is stored (never a value), through the daemon when it runs; without accounts it lists `telegram` and every `keychain:` account of the configured providers.

#### Scenario: Set from stdin
- **WHEN** the user runs `printf 'sk-test' | lh secret set kimi`
- **THEN** the secret `kimi` holds `sk-test` and the output does not contain the value

#### Scenario: Set goes through a running daemon
- **GIVEN** a daemon runs with its own secret store
- **WHEN** the user runs `printf 'sk-test' | lh secret set kimi`, then `lh secret list kimi openai`, then `lh secret rm kimi`
- **THEN** the daemon's store held `kimi` after the first command while the local store was never written, the list shows `kimi` stored and `openai` missing without the value, and after `rm` the daemon's store has no `kimi`

#### Scenario: Fallback without a daemon
- **WHEN** no daemon is running and the user runs `printf 'sk-test' | lh secret set kimi`
- **THEN** the local store holds `kimi`, stderr warns that the daemon is not running, and the exit status is 0

### Requirement: List models
`lh models` SHALL print each configured provider with its protocol, base URL, model ids and key status (`key: ok`, `key: missing (<source>)`, `key: not needed`), without printing key values. `--json` SHALL print the same data as JSON. When the daemon runs, key states and account catalogs SHALL come from the daemon (`GET /v1/models`) so that `lh` reads no secret itself.

#### Scenario: Key missing for a preset
- **WHEN** no `openai` secret is stored and the user runs `lh models`
- **THEN** the `openai` line shows `key: missing (keychain:openai)`

#### Scenario: Key status from the daemon
- **GIVEN** a daemon runs whose store holds `openai` while the local store has none
- **WHEN** the user runs `lh models openai`
- **THEN** the line shows `key: ok`
