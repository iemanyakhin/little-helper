## ADDED Requirements

### Requirement: Waiting items link to a person
A waiting item SHALL get `waiting_person_id` when its `waiting_on` resolves exactly (no case-form or guess) to one person on save; `waiting_on` SHALL stay; changing `waiting_on` SHALL resolve again; `PATCH` with `waiting_person_id` SHALL link by id or exact name.

#### Scenario: Waiting items link to a person
- **WHEN** «Олег Иванов» (alias «Олег») exists and waiting items on «олег» and «Пётр» are created, then «Пётр» is added and linked by hand
- **THEN** the first is linked, the second is not until the patch, and the person page lists the open waiting item
