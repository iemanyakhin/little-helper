## ADDED Requirements

### Requirement: People list shows persons by default
The «Люди» list SHALL show persons by default; organizations, topics and «Все» SHALL be choices of the «Кто» filter. Rows of organizations and topics without a contact SHALL show no «контактов не было».

#### Scenario: People list shows persons by default
- **WHEN** the screen opens with persons and an organization
- **THEN** only persons are listed; choosing «Все» adds the organization without «контактов не было»

### Requirement: Person page explains meetings and drops duplicates
The person page SHALL explain how calendar meetings are matched (emails and names; with no email, that the email should be added) and SHALL offer «Это дубль» on each fact, which forgets the fact (history kept).

#### Scenario: Person page explains how meetings are matched
- **WHEN** a person has an email, and then the email is removed
- **THEN** the hint names the email, then says there is no email and only named attendees count

#### Scenario: Duplicate fact is forgotten from the person page
- **WHEN** the user presses «Это дубль» on a fact
- **THEN** the fact is forgotten and disappears from the page
