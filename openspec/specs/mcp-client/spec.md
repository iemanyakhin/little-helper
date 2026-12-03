# mcp-client Specification

## Purpose
Little Helper as an MCP client: configured MCP servers (global and per project) with secrets, connections, and their tools exposed to the agent loop with risk rules.

## Requirements

### Requirement: MCP server configuration
MCP servers SHALL be configured in `<config>/mcp.yaml` (user) and `<project>/.lh/mcp.yaml` (project) under `servers:`. An entry SHALL be `stdio` (`command`, `args`, `env`, `cwd`) or `http` (`url`, `headers`), with `enabled`, `tools` rules (`read`, `write`, `external`, `off` by name or `*` pattern), `trust_read_only_hint` and `timeout_s` (1–600). Invalid names, transports, URLs (non-https except loopback), rules and unknown keys SHALL be refused.

#### Scenario: Configuration rules
- **WHEN** entries with an invalid name, an `http://` non-loopback URL, a loopback URL, stdio fields on an http entry, an unknown rule, timeout 0 and an unknown transport are validated, and a file is read, written and read again
- **THEN** only the valid ones pass, defaults (`enabled`, `trust_read_only_hint`) survive the round trip, and an unknown key fails to read

### Requirement: Secrets in MCP configuration
`${secret:<account>}` in `env` and `headers` SHALL be filled from the daemon's secret store when connecting. Files, API answers and errors SHALL hold only the placeholder; a missing account SHALL fail the connection with the command that stores it and be listed in `missing_secrets`.

#### Scenario: Secret placeholders
- **WHEN** placeholders are filled with one known and one unknown account
- **THEN** the known value is inserted, the unknown fails with `lh secret set <account>` and no value, and the accounts of an entry are listed

### Requirement: Connections to MCP servers
The daemon SHALL connect lazily before a model call that can see a server (at most once a minute after a failure, 15 s limit) and immediately on add and on listing tools. stdio servers SHALL start without a shell with a minimal environment plus their `env`; the MCP version SHALL be negotiated (2026-07-28 without `initialize`, older with it). A failure SHALL be kept as the server's error and never fail the model call.

#### Scenario: Server errors are reported, not fatal
- **WHEN** a server lacks its secret, another's program does not exist, tools are listed for it, a model call runs, invalid and duplicate entries are added and an entry is disabled
- **THEN** both report `error` with the reason, listing tools answers 502 `mcp_unavailable`, the model call runs without MCP tools, invalid entries answer 400, the duplicate 409, removing an unknown server 404, and the disabled entry shows `disabled`

### Requirement: MCP tools in the agent loop
Tools of connected servers SHALL be offered as `mcp__<server>__<tool>` with risk from a rule, else `read` for `readOnlyHint`, else `external`; `off` SHALL hide a tool. Arguments SHALL be checked against the server's schema, output SHALL be untrusted, `isError` SHALL be an error result, and approvals SHALL follow the risk class.

#### Scenario: Tools of a stdio server reach the model with risk classes
- **WHEN** a stdio server (MCP 2025-06-18) with a secret in its env is added and a thread calls its read tool, an external tool, a tool with invalid arguments, a write-by-default tool and a failing tool
- **THEN** the server is connected with its protocol and info, the file keeps the placeholder, the read tool runs without approval and its output is a data block, external calls ask, the secret reaches the server but the daemon's other variables do not, invalid arguments and `isError` are error results, the permissions view lists the tools, and after removal no MCP tool is offered

#### Scenario: Streamable HTTP server with a bearer secret
- **WHEN** an HTTP server (newest protocol) is added with `Authorization: Bearer ${secret:…}`, a `delete_*: off` rule and a `write` rule, and a thread calls a read-only, a hidden and the write tool
- **THEN** the hidden tool is neither offered nor callable, the read-only tool runs, the write tool asks once and `allow_thread` is accepted, every request carried the filled header, and no answer contains the secret

#### Scenario: Risk rules, hints and defaults
- **WHEN** risks are computed for exact rules, overlapping patterns, `off`, hints and no information, and with `trust_read_only_hint: false`
- **THEN** exact rules win, the longest pattern wins, hints give `read` only when trusted, and the default is `external`

### Requirement: Project MCP servers
A project's servers SHALL be offered and callable only in threads linked to that project, replacing a user server with the same name there.

#### Scenario: A project server is offered only in its project
- **WHEN** a project server is added and an unlinked and a linked thread see the model and call its tool
- **THEN** the user list does not show it, the project list does, the unlinked thread neither sees it nor can call it, and the linked thread does both

### Requirement: MCP servers API
The daemon SHALL serve `GET|POST /v1/mcp/servers`, `DELETE /v1/mcp/servers/{name}` and `GET /v1/mcp/servers/{name}/tools`, each with `?workspace=` for project servers, and list the feature `mcp_client` in `/v1/health`.

#### Scenario: Health lists the MCP client
- **WHEN** `/v1/health` is read and `DELETE /v1/mcp/servers` is sent
- **THEN** `mcp_client` is listed and the route exists (405, not 404)
