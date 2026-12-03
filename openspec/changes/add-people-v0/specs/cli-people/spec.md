## ADDED Requirements

### Requirement: People CLI
`lh people list|show|add|alias|merge|split|note|log|capture|proposals|accept|reject` SHALL work through the daemon; `show` SHALL print «последний контакт N дней назад (дата)» as computed by the daemon, facts with their source and privacy, interactions, waiting items and meetings.

#### Scenario: Show prints the last contact
- **WHEN** a person is added with an alias, a meeting on 2026-11-20 and a note are recorded, with today 2026-12-03
- **THEN** `lh people show` prints «последний контакт 13 дней назад (2026-11-20)», the note «вручную, личное» and the meeting; merge leaves one row in `list`, split two; an unknown name fails with «not found»
