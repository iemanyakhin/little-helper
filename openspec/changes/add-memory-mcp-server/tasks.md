# Tasks

## 1. Server

- [ ] 1.1 Daemon: external flag on search/get (private filtered), candidates from external sources, MCP access log endpoint
- [ ] 1.2 `lh mcp serve` with `memory_search`, `memory_get`, conditional `memory_propose`
- [ ] 1.3 Tests (MCP client in-process): search from another agent, private fact by id, proposal lands in review, log entry

## 2. Setup and log

- [ ] 2.1 `lh mcp log`; `lh mcp install <client> [--write]` with backups (formats verified against current docs)
- [ ] 2.2 Test: dry run

## 3. Verification

- [ ] 3.1 fmt, clippy, tests, `openspec validate --all --strict`
- [ ] 3.2 Live with the user: add the server to Claude Code or Codex, ask it about a stored preference, check `lh mcp log`
