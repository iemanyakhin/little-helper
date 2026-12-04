## ADDED Requirements

### Requirement: Counted files are searchable
A file SHALL be counted in the index status (`files`, per-root counts) only once its content is committed and visible to search, and a removed file SHALL stop being searchable no later than it stops being counted, so a client that waits for the status can search right away.

#### Scenario: Counted files are searchable during a sync
- **WHEN** a folder of 200 files is synced while another thread keeps reading the status and searching for a word every file contains
- **THEN** each search finds at least as many files as the status counted just before it, and the status ends at 200
