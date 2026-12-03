## Context

`rmcp` 3.12 (already used for the memory server) has a client with stdio-over-any-AsyncRead/Write and a reqwest streamable HTTP transport, and negotiates protocol versions: for 2026-07-28 it skips `initialize` and sends client info in each request's `_meta` (SEP-2575), for older servers it runs `initialize`. The agent loop has a static tool registry with risk classes (`read` runs, `write`/`external` ask; `external` after untrusted output always asks) and module scopes.

## Decisions

### 1. Files, not a table

Servers live in YAML next to the user's other configuration (`<config>/mcp.yaml`) and in the project's repository (`.lh/mcp.yaml`), so they are readable, diffable and travel with the project. The API and CLI edit these files (comment header, keys sorted); hand edits apply at the next model call because the files are re-read (small files, no watcher). A changed entry drops its connection and reconnects.

### 2. Secrets

Values in `env` and `headers` may contain `${secret:<account>}`. The daemon reads the accounts from its store (the vault, `add-daemon-secret-writes` / keychain-single-item-vault) right before connecting; the filled values exist only in the child's environment or the HTTP client's headers (marked sensitive). Files, API answers (`config`), logs and errors only ever hold the placeholder. A missing account fails the connection with «store it with `lh secret set <account>`», and `missing_secrets` lists it.

### 3. Connections

- stdio: `tokio::process::Command` without a shell, `env_clear` + `PATH HOME USER LOGNAME LANG LC_ALL LC_CTYPE TMPDIR SHELL` + the entry's `env`; cwd = `cwd` (with `~`), else the project folder, else home; `kill_on_drop`. The last 20 stderr lines are kept in memory (not logged) and the last 3 are appended to connection errors.
- http: `https://` only, `http://` only for 127.0.0.1/localhost/[::1]; headers as given (Authorization included).
- Lazy: `Registry::prepare_dynamic(workspace)` runs before each model call and connects enabled servers of that scope that have no live connection and were not tried in the last 60 s; connects time out after 15 s; one connect at a time. `GET …/tools` and `POST /v1/mcp/servers` connect immediately.
- Calls time out after `timeout_s` (default 60). A call on a closed connection reconnects first; a call is never retried (it may have had effects).

### 4. Tools in the registry

`tools::ToolSource` (get / offered(workspace) / all / prepare) lets the registry hold tools that change at run time; `Registry::get` now returns an owned `Arc`, `specs_in(active, workspace)` adds the dynamic tools offered in the thread's workspace, `check_in` validates dynamic arguments against the server's schema (a schema that does not compile is left to the server), `permissions` lists them. Names are `mcp__<server>__<tool>` (invalid characters → `_`, ≤ 64 bytes), so they never collide with built-ins.

Scope: a thread sees user servers plus, when linked to a project, that project's servers (which replace user servers of the same name). A call resolves the server from the calling thread's project, so a project server cannot be reached from another thread even with a guessed name. When the same exposed name exists in several scopes, `get` reports the strictest risk.

### 5. Risk classes

Order: rule for the exact tool name → longest matching `*` rule → `readOnlyHint: true` → `read` (unless `trust_read_only_hint: false`) → `external`. `off` hides the tool (not offered, calls fail as unknown). Rationale: the user added the server on purpose, so its read-only hints are believed by default (as in Claude Code); anything that is not declared read-only can change the world outside Little Helper, so it is `external`: approval each time, `allow_thread` possible except after untrusted output. A user who wants fewer prompts marks tools `write` (thread-wide approval) or `read`.

All MCP output is untrusted (`<<<DATA source=…>>>`): a mail or an issue body can carry injected instructions.

### 6. Results

Text blocks joined by newlines; without text, `structuredContent` as JSON; images/audio named and omitted; embedded resources by text or URI. `isError: true` → error result for the model. Output is truncated by the registry (32 KiB).

### 7. API

| Route | Does |
|---|---|
| `GET /v1/mcp/servers[?workspace=]` | entries of the scope with `state` (`connected`, `not_connected`, `error`, `disabled`), error, tool count, protocol, server info, missing secrets, config |
| `POST /v1/mcp/servers` | `{name, workspace?, config, replace?}` → validate, write, connect → 201 info; 400 invalid, 409 exists |
| `DELETE /v1/mcp/servers/{name}[?workspace=]` | remove from the file, close the connection |
| `GET /v1/mcp/servers/{name}/tools[?workspace=]` | connect now, tools with exposed name, risk and its source, hidden flag; 502 `mcp_unavailable` |

## Risks

- stdio servers run unsandboxed as the user (same as Claude Code/Codex); the user chooses the command. Documented in the CLI help.
- A server can lie about `readOnlyHint`: rules override; `trust_read_only_hint: false` per server.
- `launchd` gives the service a minimal `PATH`; servers started with `npx` may need an absolute command (live check).
