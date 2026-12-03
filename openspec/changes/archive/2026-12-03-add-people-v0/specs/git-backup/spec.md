## ADDED Requirements

### Requirement: People in the backup
The export SHALL add `nodes.jsonl` (typed entities) and `interactions.jsonl`, sorted by id; private entities, private interactions and interactions naming a left-out entity SHALL be left out unless `backup.include_private`. Restore SHALL read both files when present.

#### Scenario: People export leaves private out
- **WHEN** a private person, a non-private org and three interactions (one with the person, one private) are exported without private data
- **THEN** only the org and its non-private interaction are written, and with private data everything round-trips
