# cli-people Specification

## Purpose
`lh people` commands: list, show, add, merge and capture people, explaining how a name was found and which meetings count as contacts.

## Requirements

### Requirement: People CLI
`lh people list|show|add|alias|merge|split|note|log|capture|proposals|accept|reject` SHALL work through the daemon; `show` SHALL print «последний контакт N дней назад (дата)» as computed by the daemon, facts with their source and privacy, interactions, waiting items and meetings.

#### Scenario: Show prints the last contact
- **WHEN** a person is added with an alias, a meeting on 2026-11-20 and a note are recorded, with today 2026-12-03
- **THEN** `lh people show` prints «последний контакт 13 дней назад (2026-11-20)», the note «вручную, личное» and the meeting; merge leaves one row in `list`, split two; an unknown name fails with «not found»

### Requirement: People CLI explains lookups and meeting matching
`lh people show` SHALL list the candidates (name and id) when a name is ambiguous and exit non-zero. The person view SHALL say how calendar meetings are matched: with no email, that only attendees named by the person's names count and how to add an email (`lh people alias "<name>" --email …`); with emails, which emails and names count.

#### Scenario: Ambiguous name lists the candidates
- **WHEN** «Иван» is ambiguous between «Иван Петров» and «Иван Сидоров»
- **THEN** the output lists both with their ids and asks to pick one

#### Scenario: Person page explains how meetings are matched
- **WHEN** a person has no email
- **THEN** the view says «нет email» and shows `lh people alias "Иван Петров" --email`; with an email it names the email instead
