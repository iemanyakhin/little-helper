## Context

`codex app-server` (bundled in `/Applications/Codex.app/Contents/Resources/codex-cli/bin/codex`, 0.169.1 on the dev Mac) speaks JSON-RPC over stdio without the `jsonrpc` field. The relevant v2 surface, from `codex app-server generate-ts` (run with a temporary `CODEX_HOME`):

- `initialize {clientInfo {name, title, version}, capabilities}` → `{userAgent}`; then notification `initialized`.
- `account/login/start` with `{type: "chatgptAuthTokens", accessToken, chatgptAccountId, chatgptPlanType?}` (host-managed tokens); server request `account/chatgptAuthTokens/refresh {reason, previousAccountId}` → `{accessToken, chatgptAccountId, chatgptPlanType}`.
- `thread/start {cwd, approvalPolicy, sandbox: read-only|workspace-write|danger-full-access, model?, serviceName?}` → `{thread {id}, model, …}`.
- `turn/start {threadId, input: [{type: text, text, text_elements}], cwd?, approvalPolicy?, sandboxPolicy?}`; `SandboxPolicy` = `{type: readOnly, networkAccess}` | `{type: workspaceWrite, writableRoots, networkAccess, excludeTmpdirEnvVar, excludeSlashTmp}` | …; `turn/interrupt {threadId, turnId}`.
- Notifications: `item/agentMessage/delta`, `item/completed` (`commandExecution` with `command`, `exitCode`; `fileChange` with `changes[].path`; `agentMessage` with `text`), `turn/diff/updated {diff}`, `thread/tokenUsage/updated {tokenUsage.total}`, `error`, `turn/completed {turn {status, error}}`.
- Server requests: `item/commandExecution/requestApproval {itemId, approvalId?, command, cwd, reason}` and `item/fileChange/requestApproval {itemId, reason}` → `{decision: accept|acceptForSession|decline|cancel}`.

## Decisions

### 1. The daemon runs jobs, clients follow them

A job is started by `POST /v1/code/jobs` and runs in the daemon (which holds the sign-in and the secret store); clients poll `GET /v1/code/jobs/{id}?after=<seq>` and answer approvals. The CLI polls every 200 ms; the desktop app can use the same API later. Jobs live in memory (last 50); one running job per project (409 otherwise).

### 2. Auth: host-managed tokens in a private CODEX_HOME

Default `auth: siwc`: `CODEX_HOME=<data>/codex-home` and `chatgptAuthTokens` from Little Helper's sign-in, so Codex never reads or writes the user's `~/.codex` (no Keychain prompts, no login state mixed). The account id and plan come from the `https://api.openai.com/auth` claims of the stored ID token (else the access token) — read without verification because the token was validated when it was stored. **Unverified**: whether the SIWC token of Little Helper's OAuth client is accepted by Codex's backend and carries `chatgpt_account_id`; tasks.md has the live check, and `auth: codex` (the user's own Codex login, default `CODEX_HOME`) is the fallback.

### 3. Sandbox and approvals

| Little Helper | Codex |
|---|---|
| job | `approvalPolicy: on-request` (Codex asks to leave the sandbox) |
| default | `sandbox: workspace-write`, `sandboxPolicy.workspaceWrite {writableRoots: [project], networkAccess}` |
| `read_only` | `sandbox: read-only`, `sandboxPolicy.readOnly {networkAccess: false}` |
| network | `codex.yaml network` (default false) AND project `policy.shell_run_network` not false |
| never | `danger-full-access`, `approvalPolicy: never` |

Approvals map 1:1 (`accept`, `accept_for_session` → `acceptForSession`, `decline`, `cancel`); stopping a job cancels its pending approvals and sends `turn/interrupt`. A CLI without a terminal declines unless `--yes`.

### 4. Which projects

Only workspace projects made from the `code` template (`.lh/project.yaml template: code`); `local-only` projects are refused because Codex sends code to OpenAI. The project folder is the cwd and the only writable root.

### 5. Routing and terms

A job is `agent` work. If `policy.yaml` limits the ChatGPT plan to `interactive`, jobs are refused. Models: a plain Codex model name is passed as is; `auto`, `class:<c>` and `<provider>/<model>` go through the router (task `code`, origin `agent`); a `chatgpt/<model>` decision passes `<model>`, any other provider leaves Codex's default model with a note (Codex runs only OpenAI models with this login).

### 6. Program

`codex.yaml command/args` (tests: a Python fake), else `lh_platform::paths::codex_binary` (Codex app bundle, `/opt/homebrew/bin`, `~/.local/bin`, `~/.cargo/bin`, `/usr/local/bin`, `/usr/bin`). The child inherits the daemon environment (Codex runs the user's tools) plus `CODEX_HOME`; it is killed when the job ends. The last 10 stderr lines are appended to start-up errors.

## Risks

- Codex's protocol is marked experimental; the adapter is one module with a fake that mirrors 0.169.1 and a live check.
- Tokens: the access token goes only into the child's stdin; never logged.
