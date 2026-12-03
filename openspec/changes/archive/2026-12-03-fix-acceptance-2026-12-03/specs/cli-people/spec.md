## ADDED Requirements

### Requirement: People CLI explains lookups and meeting matching
`lh people show` SHALL list the candidates (name and id) when a name is ambiguous and exit non-zero. The person view SHALL say how calendar meetings are matched: with no email, that only attendees named by the person's names count and how to add an email (`lh people alias "<name>" --email …`); with emails, which emails and names count.

#### Scenario: Ambiguous name lists the candidates
- **WHEN** «Иван» is ambiguous between «Иван Петров» and «Иван Сидоров»
- **THEN** the output lists both with their ids and asks to pick one

#### Scenario: Person page explains how meetings are matched
- **WHEN** a person has no email
- **THEN** the view says «нет email» and shows `lh people alias "Иван Петров" --email`; with an email it names the email instead
