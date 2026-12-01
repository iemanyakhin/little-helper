# Tasks

## 1. Server

- [x] 1.1 Daemon: external flag on search/get (private filtered), candidates from external sources, MCP access log endpoint
- [x] 1.2 `lh mcp serve` with `memory_search`, `memory_get`, conditional `memory_propose`
- [x] 1.3 Tests (MCP client in-process): search from another agent, private fact by id, proposal lands in review, log entry (`crates/lh-cli/tests/mcp.rs`: `search_from_another_agent`, `private_fact_by_id`, `proposal_lands_in_review`, `log_entry`, plus `proposal_tool_hidden_when_off`, `daemon_not_running_fails_initialization`; store tests `mcp_log_keeps_90_days`, `mcp_candidate_keeps_its_client`)

## 2. Setup and log

- [x] 2.1 `lh mcp log`; `lh mcp install <client> [--write]` with backups (formats verified against current docs)
- [x] 2.2 Test: dry run (`dry_run`; also `write_codex_appends_with_backup`, `write_cursor_merges_with_backup`, `write_claude_code_runs_claude_mcp_add` with a stand-in `claude`)

## 3. Verification

- [x] 3.1 fmt, clippy, tests, `openspec validate --all --strict` (2026-12-01: 439 Rust tests pass, 3 ignored; 24 node UI tests; 27 specs/changes valid)
- [x] 3.2 Live with the user: add the server to Claude Code or Codex, ask it about a stored preference, check `lh mcp log`
  - Done by the agent (2026-12-01): `scripts/build-dev.sh`, `lh service restart`; against the real daemon a raw stdio handshake (`initialize` + `tools/list`, no tool call) returned server `little-helper` with `memory_search`, `memory_get` (`memory_propose` hidden, setting off); `lh mcp log` empty; `lh mcp install claude-code` (dry run) printed the command and changed no file. The user's Claude/Codex/Cursor configs were not touched.
  - Steps for the user:
    1. Make sure a preference is stored: `lh memory list` (or `lh memory add "Пишу отчёты по ГОСТ" --kind rule`).
    2. Claude Code: `lh mcp install claude-code` shows the command; run it, or `lh mcp install claude-code --write` (backs up `~/.claude.json`, then runs `claude mcp add ... --scope user`). Check: `claude mcp list` shows `little-helper` connected. Codex instead: `lh mcp install codex --write` (appends `[mcp_servers.little-helper]` to `~/.codex/config.toml`, backup kept), restart Codex, `/mcp` lists it.
    3. In a new Claude Code / Codex session ask: "What do you know about how I write reports? Use the little-helper memory." Expect a `memory_search` call and the stored fact in the answer.
    4. `lh mcp log` shows one line with the client name (e.g. `claude-code`), `memory_search` and the query.
    5. Optional: mark a fact private (`lh memory private <id>`) and ask again — it must not appear. Optional: `mcp: {allow_propose: true}` in settings.yaml, ask the agent to remember a preference, then `lh memory review` shows it `from mcp:<client>`.
  - 2026-12-01 live with Codex (ChatGPT app): search works; client showed as `unknown` (MCP 2026-07-28 sends clientInfo in `_meta`) → fixed; "what's in memory?" searched with a long sentence and got 0 results → empty query now lists stored facts and the tool description says so (`empty_query_lists_stored_facts_without_private`).
  - 2026-12-01 18:03 live final: Codex (ChatGPT app) asked "что в памяти little-helper?" → `lh mcp log`: `codex-mcp-client memory_search <empty> (4 results)`.
