## ADDED Requirements

### Requirement: Parts on the command line
`lh inbox clarify` SHALL print every part of a card, and its accept SHALL create all parts. `lh inbox accept <id> --part N` SHALL apply the edit flags to part N, and `lh inbox reject <id> --part N` SHALL remove only part N from the card.

#### Scenario: Multi-part card from the command line
- **WHEN** a two-part card exists and the user runs `lh inbox reject <id> --part 1`, then `lh inbox accept <id> --part 1 --context @дом`
- **THEN** the remaining part is created with context `@дом` and the item leaves the Inbox
