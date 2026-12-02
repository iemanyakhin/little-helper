## ADDED Requirements

### Requirement: Routing and budget on the extensions screen
The «Расширения» screen SHALL have a section «Маршрутизация и бюджет» showing class chains, task classes, key terms, spend today and this month against limits, and the latest decisions with notices, and SHALL let the user set the daily and monthly limits and the over-budget behaviour, in both themes without axe violations.

#### Scenario: Routing section
- **WHEN** the screen opens with a policy and a downgraded decision and the user saves a daily limit
- **THEN** classes, spend and the decision with its notice are shown and the new limit is saved with a toast
