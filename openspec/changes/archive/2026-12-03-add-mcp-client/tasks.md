## 1. Registry

- [x] 1.1 `tools::ToolSource` (get, offered, all, prepare); `Registry::set_source`, owned `get`, `specs_in`, `prepare_dynamic`, dynamic argument validation, permissions and composer infos include dynamic tools
- [x] 1.2 `threads.rs`: prepare dynamic tools and offer them per workspace before each model call

## 2. MCP client

- [x] 2.1 `lh-proto::mcp` types; feature `mcp_client`
- [x] 2.2 `lhd::mcp_client`: files (`mcp.yaml`, `.lh/mcp.yaml`), validation, secret placeholders, risk rules, exposed names, stdio/HTTP connect via `rmcp` (version negotiation), lazy prepare with retry, calls with timeout, result text, `ToolSource`; unit tests `risk_rules_hints_and_defaults`, `globs`, `names_and_validation` (scenario «Configuration rules»), `secret_placeholders_are_filled_and_reported` («Secret placeholders»), `config_file_round_trip_keeps_defaults`
- [x] 2.3 `mcp_client_api.rs`; health probe in `tests/http.rs` («Health lists the MCP client»)
- [x] 2.4 Mocks: `tests/mcp_mock/stdio_server.py` (MCP 2025-06-18), rmcp streamable HTTP server in the test; tests `stdio_server_tools_reach_the_model_with_risk_classes`, `http_server_with_a_bearer_secret`, `project_server_only_in_its_project`, `unavailable_servers_and_bad_configs_are_reported`

## 3. CLI

- [x] 3.1 `lh mcp add|list|rm|tools`; test `mcp_servers_cli_round_trip`

## 4. Desktop

- [x] 4.1 Tauri commands `mcp_servers`, `mcp_server_add`, `mcp_server_remove`, `mcp_server_tools`
- [x] 4.2 «MCP-серверы» section of «Расширения»; Vitest «MCP section», e2e axe both themes

## 5. Checks and live check

- [x] 5.1 fmt, clippy -D warnings, `cargo test --workspace`, `openspec validate --all --strict`
- [x] 5.2 Live check (user, after `lh service update`): `lh secret set github-mcp` (a fine-grained GitHub token, read-only); `lh mcp add github --url https://api.githubcopilot.com/mcp/ --bearer-secret github-mcp`; `lh mcp tools github` shows tools, read-only ones as «чтение (readOnlyHint)»; in `lh chat`: «какие открытые issues в iemanyakhin/little-helper?» → the model calls `mcp__github__list_issues` without approval; then a stdio server: `lh mcp add fs -- /opt/homebrew/bin/npx -y @modelcontextprotocol/server-filesystem ~/Documents` (absolute `npx`: the service's PATH is minimal) and `lh mcp tools fs`
  - Result (2026-12-03, user, checklist §6): `lh mcp add …` for an own MCP server → `lh mcp tools <name>` works; Extended → «Расширения» lists MCP servers.

Open after archive (2026-12-03, see docs/acceptance/checklist-2026-12-03.md «Открыто после архивации»): 5.2 remainder: the GitHub HTTP server with `--bearer-secret` and the model calling `mcp__github__list_issues` without approval were not checked separately.
