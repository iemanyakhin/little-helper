## ADDED Requirements

### Requirement: Lookup by part of a name
After exact names and case forms, a lookup the user confirms SHALL match names and aliases that contain every word of the query as a different word, a case form or a prefix of at least three letters. One root SHALL resolve; several SHALL be ambiguous with the candidates (`GET /v1/people/{ref}`: 409 `ambiguous`; `/v1/people/resolve`: `many`). Lookups nobody confirms SHALL stay exact.

#### Scenario: First name resolves to the only person with it
- **WHEN** «Иван Петров» and «Анна Смирнова» exist and the user asks for «Иван», «Ивана», «Петров» or «Петр»
- **THEN** each resolves to «Иван Петров»; «Ив», «Ванечка» and «Иван Петров Сидоров» resolve to nobody

#### Scenario: A first name shared by several persons is ambiguous
- **WHEN** «Иван Петров» and «Иван Сидоров» exist and the user asks for «Иван»
- **THEN** the answer is ambiguous with both, and «Сидоров» resolves to «Иван Сидоров»

### Requirement: Attendees without email
A calendar attendee without an email SHALL match a person by display name equal (after folding) to the person's name or an alias.

#### Scenario: Attendee without email matches by name
- **WHEN** an event's only attendee is «Ваня» without email and «Иван Петров» has the alias «Ваня» and no email
- **THEN** the event counts as a contact with him
