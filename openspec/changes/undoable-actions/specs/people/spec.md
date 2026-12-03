## MODIFIED Requirements

### Requirement: People tools
The model SHALL have `people_search` and `person_show` (risk `read`) and `interaction_add` (risk `write`; names must resolve to one person; runs without an approval card and reports «Записал встречу: …» with undo that deletes the record).

#### Scenario: Interaction tool asks first
- **WHEN** the model calls `interaction_add` for «Олега» «вчера»
- **THEN** the interaction is dated yesterday with the chat as source, without an approval card, and undo deletes it
