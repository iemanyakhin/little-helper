## ADDED Requirements

### Requirement: People references
The `@` picker SHALL have a group «Люди» (private persons disabled for cloud models with a reason); a `person` reference SHALL send the person card computed by code, and a reference to a private person SHALL be refused for a cloud model.

#### Scenario: @ persons in the composer
- **WHEN** «Олег» (non-private) and «Ольга» (private) exist and the user searches «ол» with a cloud model
- **THEN** both are listed with «Ольга» locked, a reference to «Ольга» answers 403, and a reference to «Олег» reaches the model as «Человек: Олег … контактов не было»
