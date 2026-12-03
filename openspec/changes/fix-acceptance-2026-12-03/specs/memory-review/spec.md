## ADDED Requirements

### Requirement: Extracted facts about other people
An extracted candidate about other people (a known person named, or kind `person`) SHALL be queued as a private `person` candidate linked to the person when exactly one is named, and SHALL be dropped when a current fact about that person says the same with names left out. The extraction prompt SHALL ask for kind `person`, `private` and the person's name for such facts.

#### Scenario: Extracted fact about a person becomes a private person fact
- **WHEN** «Иван Петров» exists and extraction proposes «Иван Петров — ищет дизайнера; телефон: …» as a non-private `fact`
- **THEN** the candidate is private, kind `person` and lists his id among entities, while «Пишет отчёты по ГОСТ» stays a non-private fact

#### Scenario: Extracted person fact the person page already has is dropped
- **WHEN** his page already has «Ищет дизайнера» and extraction proposes «Иван Петров ищет дизайнера»
- **THEN** no candidate is queued
