# cli-mcp-client Specification

## Purpose
`lh mcp` commands: add, list and remove MCP servers (stdio and HTTP) and list their tools from the terminal.

## Requirements

### Requirement: MCP servers from the command line
`lh mcp add <name> (-- <command> [args…] | --url <url>)` with `--env`, `--header`, `--bearer-secret <account>`, `--read|--write|--off <tool>`, `--cwd`, `--timeout`, `--project`, `--disabled`, `--replace`, `--json` SHALL add a server and print its state; `lh mcp list [--project] [--json]`, `lh mcp rm <name> [--project]` and `lh mcp tools <name> [--project] [--json]` (tools with risk class and its source) SHALL work against the daemon. Usage errors SHALL exit 2.

#### Scenario: MCP servers CLI round trip
- **WHEN** `lh mcp list`, `add` of the mock stdio server with rules, `tools`, an `add` with a non-https URL, an `add` without command or URL, a disabled `add` with `--bearer-secret`, `rm`, `list --json` and `tools` of the removed server run
- **THEN** the empty list says how to add, add prints «подключён, инструментов: 4» with the protocol, tools prints each risk with its source and the hidden tool, the bad URL fails naming https, the incomplete add exits 2, the disabled add prints the missing secret command and writes the placeholder, rm confirms, the list keeps the other server and the last command fails
