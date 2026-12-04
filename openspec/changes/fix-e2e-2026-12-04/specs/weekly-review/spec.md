## ADDED Requirements

### Requirement: Stale open reviews expire
An open review created 7 days ago or earlier SHALL be marked `abandoned` automatically before reviews are read, listed or started, so it is never offered to be continued.

#### Scenario: Stale open review is closed automatically
- **WHEN** a review is started on Sunday, the open review is read six days later and again eight days later
- **THEN** the first read returns it; the second answers 404, the review is `abandoned` and no review is listed as open
