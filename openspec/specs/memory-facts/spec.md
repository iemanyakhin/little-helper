# memory-facts Specification

## Purpose
Facts the assistant remembers about the user, with their source, history and privacy, under the user's control.

## Requirements

### Requirement: Fact model
A fact SHALL have: a time-ordered id, text (≤ 500 characters), kind (`preference`, `fact`, `person`, `rule`, `other`), linked entity names, scope (`user` for now), `valid_from`, `valid_to` (empty while current), `recorded_at`, source (thread id and event seq, or `manual`), confidence (0–1), `private` and `pinned` flags.

#### Scenario: Manual fact
- **WHEN** the user adds "Пишу отчёты по ГОСТ" via `lh memory add`
- **THEN** a current fact exists with source `manual`, confidence 1 and `valid_from` = now

### Requirement: History instead of overwrite
Editing a fact SHALL create a new fact that supersedes the old one; the old fact gets `valid_to` = now and stays readable in the history. Forgetting SHALL set `valid_to` without deleting. Only an explicit erase by the user SHALL delete a fact and its history.

#### Scenario: Edit keeps history
- **WHEN** the user edits "Живу в Москве" to "Живу в Санкт-Петербурге"
- **THEN** the current fact is the new one, and the history lists the old one with its validity period

#### Scenario: As of a past date
- **WHEN** a client asks which facts were current at a moment before the edit
- **THEN** the old fact is returned and the new one is not

#### Scenario: Erase
- **WHEN** the user erases a fact
- **THEN** neither the fact nor its history can be read anymore

### Requirement: Agent memory tools
The tool `memory_remember` (risk `write`) SHALL propose a fact with text, kind and entities; the approval card SHALL show the exact fact text; on approval the fact is stored with the turn's event as source. The tool `memory_forget` (risk `write`) SHALL end a fact's validity after approval. Neither tool can erase.

#### Scenario: Remember with approval
- **WHEN** the user says "запомни, что я не пью кофе" and approves the card
- **THEN** a current fact with that meaning exists, its source points to the thread event, and the tool result contains the fact id

#### Scenario: Remember denied
- **WHEN** the user denies the `memory_remember` card
- **THEN** no fact is stored

### Requirement: Private facts stay local
Facts marked `private` SHALL never be included in requests to cloud model providers; only providers marked local (e.g. Ollama) may receive them. The API and UI SHALL show the flag.

#### Scenario: Private not sent to cloud
- **WHEN** a private fact matches a request handled by a cloud model
- **THEN** the outgoing model request does not contain the fact's text

### Requirement: Memory API and CLI
The daemon SHALL expose list (filters: kind, text, include history, as of), get, add, edit, forget, erase, pin/unpin and set-private for facts under `/v1/memory/facts`. The CLI SHALL offer `lh memory list|add|edit|forget|erase|pin|private`. Erase SHALL require an explicit confirmation flag in the API (`confirm: true`) and an interactive confirmation in the CLI.

#### Scenario: Erase needs confirmation
- **WHEN** a client calls erase without `confirm: true`
- **THEN** the response is 400 `invalid_request` and the fact still exists
