## Why

The research (ADR 0006) found a strong wedge: let the user's other agents — Claude Code, Codex, Cursor — use Little Helper's memory over MCP, so preferences and facts are shared across tools instead of re-explained in each.

## What Changes

- `lh mcp serve`: an MCP server over stdio that talks to the running daemon (token auth) and exposes tools `memory_search`, `memory_get` and, when enabled, `memory_propose` (creates a review candidate — never an active fact).
- Private facts are never exposed over MCP.
- Settings `mcp.allow_propose` (default off) and an access log (which client searched what, when) visible with `lh mcp log`.
- `lh mcp install <claude-code|codex|cursor>` prints or writes the client configuration snippet (dry-run by default).

Out of scope: MCP over HTTP, exposing threads or files, writing active facts from external agents.

## Capabilities

### New Capabilities
- `memory-mcp-server`: the MCP server, its tools, privacy rules, access log and client setup helper.

### Modified Capabilities
None.

## Impact

New dependency `rmcp` (official Rust MCP SDK) in `lh-cli`; daemon gains an endpoint to record MCP access and to create candidates from external sources.
