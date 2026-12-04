# Security

Little Helper is early-stage software (phases 0–6 of the plan in `docs/concept.md` are built, manual acceptance is ongoing, there are no signed releases). Do not rely on it for sensitive data yet.

## Reporting a vulnerability

Please do not open a public issue. Use GitHub's private vulnerability reporting for this repository (Security → Report a vulnerability). Expect an answer within a few days; this is a one-person project.

## Design rules that matter for security

- Secrets (API keys, OAuth tokens, the Telegram bot token) live only in the OS secret store, in one "vault" item (macOS Keychain, Linux Secret Service), never in files, logs or git. Only the daemon reads it; clients see whether a key is set, never its value.
- The daemon `lhd` listens on loopback only; its API requires a local bearer token and rejects browser `Origin`s that are not allow-listed.
- "Sign in with ChatGPT" uses OAuth with PKCE and validates ID tokens against OpenAI's published keys.
- Facts and people marked private go only to local models, are never served over MCP and stay out of the git backup unless `backup.include_private` is set. Projects with the `local-only` policy never use cloud models, cloud speech or Codex.
- Speech is recognized on the machine; recordings are decoded in memory and never written to disk. Read-aloud renders WAV files into a private temp folder and deletes them after playing. The Piper helper gets the text as a command-line argument, visible to the same user's processes for about a second.
- Downloaded models, voices and the speech helper are checked against SHA-256 hashes pinned in the code.
- Tool calls that write files, run shell commands (read-only commands run without approval, without network and with temp-only writes; all of them are sandboxed by Seatbelt on macOS and bubblewrap on Linux), call external MCP tools, edit documents or change settings need an explicit approval; Telegram messages are treated as untrusted data and only the paired chat is served.
- There is no telemetry.
