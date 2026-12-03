# people Specification

## Purpose
People as typed memory entities with aliases, reversible merges, interactions and last contact computed by code, capture through review, private by default, plus people tools and API.

## Requirements

### Requirement: Typed entities with aliases
The memory SHALL hold typed entities (`person`, `org`, `topic`) with a stable id, a canonical name, explicit aliases and emails. Lookups SHALL match ids, emails and names or aliases after folding case, `ё`, diacritics and spacing; a second tier SHALL match Russian case forms by endings for lookups the user confirms; diminutives SHALL never be guessed. A name that matches several entities SHALL be reported as ambiguous with its candidates, never resolved silently.

#### Scenario: Alias resolution
- **WHEN** «Иван Петров» (alias «Ваня», «Иван») and «Иван Сидоров» (alias «Иван», email `Ivan@Sidorov.ru`) exist
- **THEN** «ВАНЯ», «Ивана Петрова» and the email resolve to one person each, «Иван» answers 409 `ambiguous` naming both, and «Ванечка» is not found

### Requirement: Reversible merge
Merging entity B into A SHALL only mark B as merged into A; B's names, emails, facts and interactions SHALL stay recorded on B and be shown on A. Split SHALL undo the merge and everything SHALL return to B.

#### Scenario: Merge and split keep provenance
- **WHEN** «Ваня» with a note and an interaction is merged into «Иван Петров» and later split
- **THEN** after the merge the person page of «Иван Петров» shows the fact with its source and the interaction, and the list has one person; after the split both are back on «Ваня»

### Requirement: Interactions and last contact computed by code
Interactions (`meeting`, `conversation`, `message`) SHALL have a calendar date computed by code from a date or phrase, people, a note and a source. Last contact, its distance in days, contact count, open waiting items and upcoming meetings SHALL be computed by code; dates after today SHALL not count as contacts.

#### Scenario: Last contact is computed by code
- **WHEN** with today 2026-12-03 interactions with «Олег» are recorded on 2026-11-20, «вчера» and 2026-12-10
- **THEN** the last contact is 2026-12-02, one day ago, with two contacts

#### Scenario: Calendar meetings count as contacts
- **WHEN** cached calendar events have the person's email as an attendee on 2026-11-23 and 2026-12-08
- **THEN** the last contact is 2026-11-23 (10 days) and the upcoming list has the 2026-12-08 meeting

### Requirement: Capture by phrase goes through review
`POST /v1/people/capture` SHALL ask the capture model for people, kind, time phrase, note and facts, compute the date by code, resolve names, and store only a proposal. Accept SHALL require a choice for ambiguous names, create new private persons, the interaction and private facts; reject SHALL store nothing.

#### Scenario: Capture by phrase goes through review
- **WHEN** «вчера встретил Ивана и Машу…» is captured with two Ivans known
- **THEN** the proposal is dated yesterday, Ivan is ambiguous and Маша new, accept without a choice answers 409, accept with a choice records the interaction and the private fact, and a rejected proposal changes nothing

### Requirement: Private by default
New persons and facts recorded about people SHALL be private. Interactions SHALL be private while any of their people is. Cloud models SHALL not receive private persons, private facts or private interactions (tools, `@` references); local models SHALL.

#### Scenario: Private by default
- **WHEN** a cloud model calls `person_show` and `people_search` for a private person, then for the same person marked non-private with one private and one non-private fact
- **THEN** the first calls return no data about the person, the last shows only the non-private fact and says that one private fact is hidden

### Requirement: People tools
The model SHALL have `people_search` and `person_show` (risk `read`) and `interaction_add` (risk `write`, the approval shows the record; names must resolve to one person).

#### Scenario: Interaction tool asks first
- **WHEN** the model calls `interaction_add` for «Олега» «вчера»
- **THEN** the approval describes «разговор — Олег», nothing is stored before approval, and after approval the interaction is dated yesterday with the chat as source

### Requirement: Migration of entity names
At start the daemon SHALL create typed entities for fact entity names no entity covers: persons (private) for names used by `person` facts, else topics; a second run SHALL create nothing.

#### Scenario: Migration of entity names
- **WHEN** facts name «Иван» (a person fact) and «образование»
- **THEN** a private person «иван» and a topic «образование» are created once, and the person fact belongs to the person

### Requirement: People API
The daemon SHALL serve `/v1/people` (list, create), `/v1/people/{ref}` (page, patch), aliases, merge, split, notes, interactions, resolve, capture, proposals and SSE `people_changed`, with feature `people` in health, on both memory engines.

#### Scenario: Same behavior on both engines
- **WHEN** the API runs on the Relate engine: create, interaction, merge, split
- **THEN** results equal those on SQLite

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
