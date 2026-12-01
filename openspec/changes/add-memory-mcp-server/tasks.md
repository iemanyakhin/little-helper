# Tasks

## 1. Server

- [x] 1.1 Daemon: external flag on search/get (private filtered), candidates from external sources, MCP access log endpoint
- [x] 1.2 `lh mcp serve` with `memory_search`, `memory_get`, conditional `memory_propose`
- [x] 1.3 Tests (MCP client in-process): search from another agent, private fact by id, proposal lands in review, log entry (`crates/lh-cli/tests/mcp.rs`: `search_from_another_agent`, `private_fact_by_id`, `proposal_lands_in_review`, `log_entry`, plus `proposal_tool_hidden_when_off`, `daemon_not_running_fails_initialization`; store tests `mcp_log_keeps_90_days`, `mcp_candidate_keeps_its_client`)

## 2. Setup and log

- [x] 2.1 `lh mcp log`; `lh mcp install <client> [--write]` with backups (formats verified against current docs)
- [x] 2.2 Test: dry run (`dry_run`; also `write_codex_appends_with_backup`, `write_cursor_merges_with_backup`, `write_claude_code_runs_claude_mcp_add` with a stand-in `claude`)

## 3. Verification

- [ ] 3.1 fmt, clippy, tests, `openspec validate --all --strict`
- [ ] 3.2 Live with the user: add the server to Claude Code or Codex, ask it about a stored preference, check `lh mcp log`
