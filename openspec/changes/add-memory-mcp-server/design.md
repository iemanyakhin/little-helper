## Context

Memory API and review queue from `add-memory-facts`, search from `add-memory-retrieval`. The daemon requires a bearer token (read by the CLI from the data dir). MCP clients start servers as subprocesses over stdio.

## Decisions

1. `rmcp` server in `lh-cli` (`lh mcp serve`), using the shared `lh-client` crate to call the daemon; client name taken from MCP `initialize` clientInfo.
2. Daemon endpoint `POST /v1/memory/candidates` with `source: {kind: "mcp", client}`; search/get endpoints get a `external=true` flag that forces private filtering server-side (defense in depth, not only in the MCP layer).
3. Access log in SQLite `mcp_access` table; `GET /v1/mcp/log`.
4. Config writers: Claude Code (`claude mcp add` command printed, or `~/.claude.json` edit), Codex (`~/.codex/config.toml` `[mcp_servers.little-helper]`), Cursor (`~/.cursor/mcp.json`); verify exact formats against current docs during implementation; dry-run default.

## Risks / Trade-offs

- [Client config formats change] → printed snippets first; `--write` only for verified formats.

## Implementation notes and deviations (2026-12-01)

Implemented with `rmcp` 3.12 (default features off; `server` + `transport-io`, tests add `client`). The handler is written by hand (`ServerHandler::initialize/list_tools/call_tool`), no macros, because the tool list depends on a daemon setting.

1. **Accepted MCP candidates become `manual` facts.** `lh-memory` has no external source kind and adding one would change both engines and the backup export. The candidate keeps `mcp:<client>` while it waits for review (CLI and desktop show it); once the user accepts it, it is a fact the user confirmed, stored with source `manual`.
2. **No separate "record access" endpoint.** The daemon records the access itself on every request with `external=true` (search, get, propose), with the client name from the `client` query parameter. One round trip per tool call, and nothing can query memory as an external caller without leaving a log entry. `GET /v1/mcp/log` reads it; entries older than 90 days are deleted on each insert and hidden on read.
3. **Search endpoint.** The HTTP API had no ranked search (the `text` filter of `GET /v1/memory/facts` is a substring filter), so `GET /v1/memory/search?q=&limit=&history=&external=&client=` exposes the hybrid search the agent's `memory_search` tool uses. `GET /v1/memory/facts/{id}?external=true` answers `404 not_found` with the same message for a private and for a missing fact.
4. **Candidate body.** `POST /v1/memory/candidates` takes `source` in the existing `FactSource` wire form (`{"type": "mcp", "client": ...}`, tag `type`, not `kind`). Only `mcp` sources are accepted there; with `mcp.allow_propose` off it answers `403 forbidden` (defense in depth: the MCP server also hides and refuses the tool).
5. **`GET /v1/mcp`** returns `{allow_propose}`. `lh mcp serve` calls it during `initialize` (which fails with "Little Helper daemon is not running at … Start it with `lhd` …" when the daemon is down, or with the API error when the token is wrong) and again on every `tools/list`, so a settings change takes effect without restarting the client.
6. **Client configuration** (formats checked against the official docs on 2026-12-01: docs.anthropic.com/en/docs/claude-code/mcp, developers.openai.com/codex/mcp, cursor.com/docs/context/mcp). The command is the absolute path of the running `lh` plus `mcp serve`; `LH_HOME` and a non-default `LH_DAEMON` are passed as env.
   - Claude Code: `--write` runs the documented `claude mcp add little-helper --transport stdio --scope user [--env K=V] -- <lh> mcp serve` after copying `~/.claude.json` to a backup, instead of editing `~/.claude.json` ourselves: the docs document the command and the file location, but not the exact JSON key for user scope, and Claude Code rewrites that file while it runs.
   - Codex: `--write` appends a `[mcp_servers.little-helper]` table (`command`, `args`, optional `.env`) to `~/.codex/config.toml`, leaving the rest of the file byte for byte; an existing table with other content is not touched (the user is told to edit it).
   - Cursor: `--write` merges `mcpServers.little-helper = {type: "stdio", command, args, env?}` into `~/.cursor/mcp.json`; an invalid file is never overwritten. The file is rewritten by `serde_json`, so key order and formatting of the rest of the file may change (the backup keeps the original).
   - All three were verified, so all three support `--write`; none is print-only. Backups are `<file>.lh-backup-<YYYYMMDD-HHMMSS>` next to the file.

## Live finding (2026-12-01)

Codex in the ChatGPT app (app-server 0.171.0-alpha) speaks MCP 2026-07-28, which has no `initialize`: client identity arrives per request in `_meta` (`io.modelcontextprotocol/clientInfo`, SEP-2575). The access log showed `unknown` until `call_tool` used `RequestContext::client_info()` (meta first, then handshake). Test: `stateless_client_named_in_request_meta`. `lh mcp serve` also appends each `initialize` identity to `<logs>/mcp-clients.log` for diagnosis (legacy handshakes only).
