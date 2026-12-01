# Security

Little Helper is early-stage software (phase 1 of the plan in `docs/concept.md`). Do not rely on it for sensitive data yet.

## Reporting a vulnerability

Please do not open a public issue. Use GitHub's private vulnerability reporting for this repository (Security → Report a vulnerability). Expect an answer within a few days; this is a one-person project.

## Design rules that matter for security

- Secrets (API keys, OAuth tokens) live only in the OS secret store (macOS Keychain, Linux Secret Service), never in files, logs or git.
- The daemon `lhd` listens on loopback only; its API requires a local bearer token and rejects browser `Origin`s that are not allow-listed.
- "Sign in with ChatGPT" uses OAuth with PKCE and validates ID tokens against OpenAI's published keys.
