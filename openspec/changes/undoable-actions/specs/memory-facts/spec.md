## MODIFIED Requirements

### Requirement: Agent memory tools
The tool `memory_remember` (risk `write`) SHALL first check for a duplicate and report «Уже помню: …» without storing or asking. When the user's latest message asks explicitly to remember («запомни», «remember»), the fact SHALL be stored at once with the turn's event as source and reported «Запомнил: …» with undo (erase of the new fact). Otherwise a user-scope fact SHALL become a suggestion in «Предложено запомнить» (undo rejects it), and a project-scope fact SHALL ask with a card showing the exact text. The tool `memory_forget` (risk `write`) SHALL end a fact's validity, without a card after an explicit «забудь»/«forget» and after approval otherwise, and report «Больше не учитываю: …» with undo that makes the fact current again. Neither tool can erase.

#### Scenario: Remember with approval
- **WHEN** the user says "запомни, что я не пью кофе" and the model calls `memory_remember`
- **THEN** no card is shown, a current fact with that meaning exists, its source points to the thread event, the tool result contains the fact id, and undo erases it

#### Scenario: Remember denied
- **WHEN** a project-scope `memory_remember` the user did not ask for shows a card and the user denies it
- **THEN** no fact is stored

#### Scenario: Not asked to remember
- **WHEN** the model calls `memory_remember` while the user's message does not ask to remember
- **THEN** no fact is stored and a suggestion with that text waits in «Предложено запомнить»

#### Scenario: Duplicate before anything
- **WHEN** the model calls `memory_remember` with a fact that is already remembered
- **THEN** no card is shown, nothing is stored, and `action_done` says «Уже помню: …» without undo

#### Scenario: Forget and bring back
- **WHEN** the user says «забудь, что я живу в Москве», the fact is forgotten without a card, and the user undoes it
- **THEN** a current fact with the same text exists again

### Requirement: Facts about other people are person facts
A fact that names a known person (all words of a name or alias, case forms allowed, in the text or its entities) or has kind `person` SHALL be stored by `memory_remember` as a private `person` fact in the user scope, linked to the person (id and name as entities) when exactly one person is named; a card, when one is shown, SHALL say so. Any fact about other people written outside the user scope by any path SHALL be stored private, so project memory files and backups without private data never carry it.

#### Scenario: Remembered fact about a person goes to the person
- **WHEN** «Иван Петров» exists and the user asks to remember «Иван Петров ищет дизайнера»
- **THEN** the description names «Иван Петров», the fact is private, kind `person`, user scope, shows on his page, and «Ищет дизайнера» about him later answers `already_remembered`

#### Scenario: Project memory never stores a public fact about a person
- **WHEN** a fact «Иван Петров — ищет дизайнера» is added in scope `project:p1` while the person exists
- **THEN** it is stored private, while «Сборка через make» in the same scope is not
