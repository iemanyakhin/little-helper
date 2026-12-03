## ADDED Requirements

### Requirement: People with open waiting items
With the productivity module on, the brief SHALL list persons with open waiting items under «Ждём от людей» as «• name — count», most first.

#### Scenario: Brief names people with waiting items
- **WHEN** «Олег» has one open waiting item and a brief is made
- **THEN** its text has «Ждём от людей» and «Олег — 1»
