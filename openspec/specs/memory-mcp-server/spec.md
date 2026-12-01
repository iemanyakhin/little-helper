# memory-mcp-server Specification

## Purpose
Shares the user's memory with other AI agents through MCP, read-mostly and without private facts.

## Requirements

### Requirement: MCP server over stdio
`lh mcp serve` SHALL run an MCP server on stdio that connects to the running daemon; if the daemon is not running it SHALL fail the MCP initialization (or, for clients of protocol versions without `initialize`, each request) with an error telling how to start it. It SHALL expose `memory_search` (query, limit, include_history) and `memory_get` (id) returning fact text, kind, validity and source.

#### Scenario: Search from another agent
- **WHEN** an MCP client calls `memory_search` with "отчёты"
- **THEN** it receives matching current facts such as "Пишу отчёты по ГОСТ" with ids

### Requirement: Overview without keywords
`memory_search` with an empty or missing query SHALL return stored current facts (pinned first, then newest, up to the limit), never private ones, so broad questions get an answer.

#### Scenario: Empty query lists facts
- **WHEN** an MCP client calls `memory_search` without a query
- **THEN** it receives the stored non-private facts

### Requirement: Client identity
The client name used in the access log SHALL come from the request's `_meta` client info (MCP versions without `initialize`) when present, else from the `initialize` handshake, else `unknown`.

#### Scenario: Stateless client named in request meta
- **WHEN** a client sends `tools/call` without `initialize`, naming itself `codex-mcp-client` in `_meta`
- **THEN** the access log entry shows `codex-mcp-client`

### Requirement: No private facts over MCP
Facts marked private SHALL never be returned by any MCP tool, regardless of query or id.

#### Scenario: Private fact by id
- **WHEN** an MCP client calls `memory_get` with the id of a private fact
- **THEN** the tool returns "not found"

### Requirement: Proposals only as candidates
When `mcp.allow_propose` is on, the tool `memory_propose` (text, kind, entities) SHALL add a review candidate with source `mcp:<client name>`; it SHALL never create or change an active fact. When off, the tool SHALL not be listed.

#### Scenario: Proposal lands in review
- **WHEN** a client proposes "Предпочитает TypeScript"
- **THEN** a candidate with source `mcp:<client>` appears in the review queue and no fact is created

### Requirement: Access log
Each MCP tool call SHALL be recorded (time, client name, tool, query or id, number of results) and shown by `lh mcp log`; entries older than 90 days SHALL be deleted.

#### Scenario: Log entry
- **WHEN** Claude Code searches memory once
- **THEN** `lh mcp log` shows one entry with the client name and query

### Requirement: Client setup helper
`lh mcp install <claude-code|codex|cursor>` SHALL print the configuration needed for that client to start `lh mcp serve`; with `--write` it SHALL add it to the client's user configuration after showing the change, keeping a backup of the previous file.

#### Scenario: Dry run
- **WHEN** the user runs `lh mcp install claude-code`
- **THEN** the snippet is printed and no file is modified
