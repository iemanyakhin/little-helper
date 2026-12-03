## ADDED Requirements

### Requirement: Typed entities and interactions in the store
Both engines SHALL store typed entity records and interaction records as given (insert or replace by id, list, delete), each write in one transaction, surviving a reopen, and SHALL pass the same contract tests.

#### Scenario: Same people behavior on both engines
- **WHEN** the contract suite stores entities with aliases and emails, replaces and deletes them, merges and splits across a reopen, and stores, replaces and deletes interactions
- **THEN** Relate and SQLite return the same records and resolutions
