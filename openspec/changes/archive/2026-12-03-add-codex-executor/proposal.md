## Why

ADR 0006 §4 and the Ф5 row: code tasks go through the Codex app-server with the user's «Sign in with ChatGPT» token instead of a code executor of our own (demo scenario 2). The user signs in to ChatGPT in Little Helper already (`lh login chatgpt`); `code` projects exist (Ф4, template `code`). Codex brings its own sandbox, tools and approvals; Little Helper must start it, give it the token, map its sandbox and approvals to the project's policy, show progress and let the user approve.

## What Changes

- **Executor** `lhd::codex`: a job runs `codex app-server` over stdio (JSON-RPC lines, protocol checked against codex-cli 0.169.1 `generate-ts`): `initialize` + `initialized`, `account/login/start {type: chatgptAuthTokens, accessToken, chatgptAccountId, chatgptPlanType}` from Little Helper's sign-in with `CODEX_HOME=<data>/codex-home` (the user's own `~/.codex` is never touched), `thread/start` and `turn/start` in the project folder, notifications until `turn/completed`; `account/chatgptAuthTokens/refresh` is answered with fresh tokens; command and file-change approvals wait for the user; other server requests are refused.
- **Sandbox/approval mapping**: approval policy `on-request`; sandbox `workspace-write` with the project as the only writable root, or `read-only` for read-only jobs; network off unless `codex.yaml` `network: true` and the project's `policy.shell_run_network` allows it; never `danger-full-access`. Only `code` projects; `local-only` projects are refused (Codex sends code to OpenAI).
- **Routing**: jobs are `agent` work of task `code`: refused when `keys.chatgpt` is `interactive`; `auto`/`class:`/`chatgpt/<model>` models go through the router.
- **Config** `<config>/codex.yaml`: `command`, `args`, `auth: siwc|codex`, `model`, `network`; the program is found in the Codex app bundle or usual folders (`lh-platform::paths::codex_binary`).
- **Tokens**: `ChatgptAuth::codex_tokens()` — fresh access token plus account id and plan from the `https://api.openai.com/auth` claims.
- **API** `/v1/code/jobs` (start, list, show with events after a sequence number, approve, stop), feature `code`.
- **CLI** `lh code <project> "<task>" [--model] [--read-only] [--yes] [--detach] [--json]`: follows the job, streams Codex's text, asks for approvals in a terminal (declines without one unless `--yes`), prints the diff.

Out of scope: jobs surviving a daemon restart (in memory, last 50), steering a running turn, the desktop screen for jobs (CLI and API first), giving Codex the memory MCP server, the Codex app's own login (`auth: codex` uses whatever login `~/.codex` has).

## Capabilities

### New Capabilities
- `codex-executor`: jobs, protocol, auth, sandbox mapping, approvals, API.
- `cli-code`: `lh code`.

## Impact

`lh-proto::code`, `compat::CODE`; `lhd::codex`, `codex_api`, `Options::with_codex_auth`, `main.rs` (shares the ChatGPT sign-in); `lh-models` `ChatgptAuth::codex_tokens`, `jwt::unverified_claims`; `lh-platform::paths::codex_binary`; `lh-cli/src/code.rs`; fake app-server `crates/lhd/tests/codex_mock/app_server.py`.
