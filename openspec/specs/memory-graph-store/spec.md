# memory-graph-store Specification

## Purpose
One storage contract for long-term memory so the graph engine can be swapped (Relate or SQLite) without changing behavior.

## Requirements

### Requirement: Storage contract
All memory reads and writes SHALL go through one storage interface supporting: add fact with entities, get fact, list current facts with filters, list a fact's history, supersede, end validity, erase, facts linked to an entity, and "as of" queries. Two implementations — Relate and SQLite — SHALL pass the same contract test suite.

#### Scenario: Same behavior on both engines
- **WHEN** the contract suite runs against the Relate and the SQLite implementation
- **THEN** every test passes on both

### Requirement: Storage location and ownership
The user scope SHALL be stored in `memory/user.rl` (Relate) under the data directory; only the daemon opens it. The engine SHALL be selectable with `memory.engine: relate|sqlite` (default `relate`), and the daemon SHALL refuse to start with a clear error if the store is locked by another process.

#### Scenario: Store locked
- **WHEN** another process holds the memory store open and the daemon starts
- **THEN** the daemon exits with an error naming the store path and the lock

### Requirement: Durability
A fact write acknowledged by the API SHALL survive a crash or kill of the daemon.

#### Scenario: Kill after write
- **WHEN** a fact is added, the API returns success and the daemon is killed with SIGKILL
- **THEN** after restart the fact is present and current

### Requirement: Typed entities and interactions in the store
Both engines SHALL store typed entity records and interaction records as given (insert or replace by id, list, delete), each write in one transaction, surviving a reopen, and SHALL pass the same contract tests.

#### Scenario: Same people behavior on both engines
- **WHEN** the contract suite stores entities with aliases and emails, replaces and deletes them, merges and splits across a reopen, and stores, replaces and deletes interactions
- **THEN** Relate and SQLite return the same records and resolutions
