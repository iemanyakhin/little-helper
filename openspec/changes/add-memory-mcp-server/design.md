## Context

Memory API and review queue from `add-memory-facts`, search from `add-memory-retrieval`. The daemon requires a bearer token (read by the CLI from the data dir). MCP clients start servers as subprocesses over stdio.

## Decisions

1. `rmcp` server in `lh-cli` (`lh mcp serve`), using the shared `lh-client` crate to call the daemon; client name taken from MCP `initialize` clientInfo.
2. Daemon endpoint `POST /v1/memory/candidates` with `source: {kind: "mcp", client}`; search/get endpoints get a `external=true` flag that forces private filtering server-side (defense in depth, not only in the MCP layer).
3. Access log in SQLite `mcp_access` table; `GET /v1/mcp/log`.
4. Config writers: Claude Code (`claude mcp add` command printed, or `~/.claude.json` edit), Codex (`~/.codex/config.toml` `[mcp_servers.little-helper]`), Cursor (`~/.cursor/mcp.json`); verify exact formats against current docs during implementation; dry-run default.

## Risks / Trade-offs

- [Client config formats change] → printed snippets first; `--write` only for verified formats.
