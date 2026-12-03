# memory-review Specification

## Purpose
Lets the assistant learn from conversations without silently storing anything: extracted facts wait for the user's decision.

## Requirements

### Requirement: Automatic extraction
When `memory.extract` is on (default on), after each finished turn the daemon SHALL ask the extraction model (`memory.extract_model`, default: the default model) for durable facts about the user found in that turn, using a structured-output schema, and SHALL store results as candidates with the turn's events as source. Extraction failures SHALL be logged and never affect the turn.

#### Scenario: Candidate from a conversation
- **WHEN** the user writes "я переехал в Казань" and the turn finishes
- **THEN** a candidate "Живёт в Казани" (kind `fact`) with the source event appears in the review queue, and no current fact is created

#### Scenario: Extraction disabled
- **WHEN** `memory.extract` is off
- **THEN** no extraction request is made after turns

### Requirement: Duplicates and conflicts
A candidate that duplicates a current fact (same meaning by normalized text similarity above a threshold) SHALL be dropped. A candidate that contradicts a current fact on the same entity SHALL be marked as a proposed replacement of that fact.

#### Scenario: Duplicate dropped
- **WHEN** the extractor proposes "Не пьёт кофе" while "Не пью кофе" is current
- **THEN** no candidate is added

#### Scenario: Proposed replacement
- **WHEN** "Живёт в Москве" is current and the extractor proposes "Живёт в Казани"
- **THEN** the candidate is marked as replacing the Moscow fact; accepting it supersedes that fact

### Requirement: Sensitive candidates
Candidates about health, finances, religion, politics, sexuality or third persons' private details SHALL be marked `private` by the extractor, and extraction SHALL run only on models allowed to see the turn's content (never send private facts to cloud models).

#### Scenario: Health detail
- **WHEN** the user mentions a medical diagnosis
- **THEN** the resulting candidate is marked private

### Requirement: Review queue
`GET /v1/memory/candidates` SHALL list pending candidates with text, kind, source and proposed replacement; `accept` (optionally with edited text) SHALL create the fact (or supersede), `reject` SHALL discard it. Candidates older than 30 days SHALL expire. `lh memory review` SHALL walk the queue interactively.

#### Scenario: Accept with edit
- **WHEN** the user accepts a candidate after editing its text
- **THEN** a current fact with the edited text exists and the candidate is gone

### Requirement: Extracted facts about other people
An extracted candidate about other people (a known person named, or kind `person`) SHALL be queued as a private `person` candidate linked to the person when exactly one is named, and SHALL be dropped when a current fact about that person says the same with names left out. The extraction prompt SHALL ask for kind `person`, `private` and the person's name for such facts.

#### Scenario: Extracted fact about a person becomes a private person fact
- **WHEN** «Иван Петров» exists and extraction proposes «Иван Петров — ищет дизайнера; телефон: …» as a non-private `fact`
- **THEN** the candidate is private, kind `person` and lists his id among entities, while «Пишет отчёты по ГОСТ» stays a non-private fact

#### Scenario: Extracted person fact the person page already has is dropped
- **WHEN** his page already has «Ищет дизайнера» and extraction proposes «Иван Петров ищет дизайнера»
- **THEN** no candidate is queued
