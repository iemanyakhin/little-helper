## Why

Phase 5 (concept §1 «навыки — `SKILL.md` и MCP», §5.9 table «MCP | `rmcp`», Ф5 row: «MCP (почта, GitHub)»). The agent's tools are fixed today; MCP is the standard way to give it the user's mail, GitHub, files and other services without writing an adapter per service. Little Helper already *serves* MCP (memory for other agents, Ф2); it does not use other servers yet.

## What Changes

- **Configuration** `<config>/mcp.yaml` (user) and `<project>/.lh/mcp.yaml` (project): `servers: {<name>: {transport: stdio|http, command, args, env, cwd | url, headers, enabled, tools: {<name or *pattern>: read|write|external|off}, trust_read_only_hint, timeout_s}}`; files are re-read before every model call. `${secret:<account>}` in `env` and `headers` is filled from the daemon's secret store (the vault) when connecting and never written, logged or returned.
- **Client** (`lhd::mcp_client`, `rmcp` client): stdio (no shell, minimal environment) and streamable HTTP (`https://`, or `http://` on loopback); the protocol version is negotiated by `rmcp` (2026-07-28 without `initialize`, client info in each request's `_meta`; older servers with `initialize`). Lazy connection before a model call that can see the server, kept open, retried at most once a minute after a failure; stderr tail in errors.
- **Tools for the agent**: `mcp__<server>__<tool>` added to the registry through a new dynamic `ToolSource`; risk from a rule, else `read` for `readOnlyHint` tools, else `external`; `off` hides a tool; output is untrusted (data block), so `external` calls after it always ask; approval cards show server, tool and arguments; project servers only in threads of their project (and replace a user server with the same name there). Errors (server down, missing secret, timeout, `isError`) become error results.
- **API** `/v1/mcp/servers` (list with state, add + connect, remove, tools with risk), feature `mcp_client`.
- **CLI** `lh mcp add|list|rm|tools` next to the existing `lh mcp serve|log|install`.
- **Desktop**: section «MCP-серверы» of the «Расширения» screen.

Out of scope: OAuth sign-in for remote MCP servers (use a token secret for now), MCP resources/prompts/sampling/elicitation, sandboxing stdio servers (they run as the user, like in Claude Code and Codex), notifications `tools/list_changed` (the list is refreshed on reconnect and by `lh mcp tools`).

## Capabilities

### New Capabilities
- `mcp-client`: configuration, connections, tools in the agent loop, API.
- `cli-mcp-client`: `lh mcp add|list|rm|tools`.

### Modified Capabilities
- `desktop-extensions` (added by add-skills-registry): «MCP-серверы» section.

## Impact

`lh-proto::mcp`, `compat::MCP_CLIENT`; `lhd::mcp_client`, `mcp_client_api`, `tools::ToolSource` (registry: owned `get`, `specs_in`, `prepare_dynamic`), `threads.rs` (prepare + specs per workspace); `rmcp` client features in lhd; `lh-cli/src/mcp_servers.rs`; test mocks: a Python stdio server (MCP 2025-06-18) and an `rmcp` streamable HTTP server (newest protocol).
