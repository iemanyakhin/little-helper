## ADDED Requirements

### Requirement: Remembering a known fact stores nothing new
`memory_remember` SHALL NOT store a fact that duplicates a current fact in the asked scope or the user scope (extraction similarity; for a fact about a person, compared with that person's facts with names left out). It SHALL answer `already_remembered: true` with the existing fact id so the model says «уже помню»; a private fact's text SHALL NOT go to a cloud model. A statement and its negation SHALL never be duplicates.

#### Scenario: Remembering the same fact twice stores it once
- **WHEN** the user approves `memory_remember` «Пишу отчёты по ГОСТ» and later «Пишет отчёты по ГОСТ»
- **THEN** one fact is stored, the second call answers `already_remembered` with the first fact's id, and «Не пишу отчёты по ГОСТ» is still stored as a new fact

### Requirement: Facts about other people are person facts
A fact that names a known person (all words of a name or alias, case forms allowed, in the text or its entities) or has kind `person` SHALL be stored by `memory_remember` as a private `person` fact in the user scope, linked to the person (id and name as entities) when exactly one person is named; the approval card SHALL say so. Any fact about other people written outside the user scope by any path SHALL be stored private, so project memory files and backups without private data never carry it.

#### Scenario: Remembered fact about a person goes to the person
- **WHEN** «Иван Петров» exists and the user approves `memory_remember` «Иван Петров ищет дизайнера»
- **THEN** the card names «Иван Петров», the fact is private, kind `person`, user scope, shows on his page, and «Ищет дизайнера» about him later answers `already_remembered`

#### Scenario: Project memory never stores a public fact about a person
- **WHEN** a fact «Иван Петров — ищет дизайнера» is added in scope `project:p1` while the person exists
- **THEN** it is stored private, while «Сборка через make» in the same scope is not

### Requirement: Cleanup of person facts in project memory
`POST /v1/memory/privatize-people` SHALL list non-private facts about other people outside the user scope (current and past versions) and change nothing unless `apply` is true; with `apply` it SHALL mark them private and return them.

#### Scenario: Cleanup marks old person facts in project memory private
- **WHEN** a project fact about «Иван Петров» was stored before the person existed, then the person is added
- **THEN** a dry run lists only that fact and changes nothing, `apply` marks it private, other project facts stay, and a second run finds nothing
