## Why

Phase 2 starts the core value of Little Helper (concept §5.4): the assistant remembers facts about the user with their source and history, and the user stays in control of what is remembered. Everything later in Ф2 (retrieval, the Memory screen, git backup, the MCP server) reads and writes through what this change defines.

## What Changes

- New crate `lh-memory` with a `MemoryGraph` trait and two implementations: Relate (embedded graph, one `.rl` file per scope; ADR 0002) and SQLite (tests and fallback), both passing one contract test suite.
- Fact model: text, kind, entities, scope, bitemporal validity (`valid_from`/`valid_to`, `recorded_at`), source (thread event or manual), confidence, `private` flag, `pinned`; updates supersede instead of overwriting.
- Agent tools: `memory_remember` (risk `write`, so the user approves each fact in the approval card) and `memory_forget` (ends validity, keeps history).
- Automatic extraction after finished turns proposes candidates into a review queue; nothing extracted becomes active without the user accepting it. Likely duplicates are dropped; sensitive candidates are marked private.
- Private facts are never sent to cloud models.
- Daemon API for facts and candidates; CLI `lh memory list|add|edit|forget|erase|review`.

Out of scope: search and context injection (`add-memory-retrieval`), UI screens (`add-memory-ui`), backup (`add-git-backup`), MCP (`add-memory-mcp-server`), project scopes (Ф4), embeddings, consolidation ("sleep") job.

## Capabilities

### New Capabilities
- `memory-graph-store`: the storage contract and its Relate/SQLite implementations.
- `memory-facts`: the fact model, history, privacy, agent tools and API.
- `memory-review`: automatic extraction into a review queue and its handling.

### Modified Capabilities
None.

## Impact

New crate `lh-memory` (depends on `relate` — heavy build, isolated in its own crate per ADR 0002) used by `lhd`. New tools in the registry, new API routes, new CLI commands, new settings (`memory.extract`, `memory.extract_model`).
