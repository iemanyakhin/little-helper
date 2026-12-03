# desktop-people Specification

## Purpose
The «Люди» screen of the desktop app: the list of people, the person page with aliases, facts with sources and meetings, and review of captured people.

## Requirements

### Requirement: People list
The desktop app SHALL have a «Люди» screen in Simple and Extended modes (sidebar and ⌘K): a searchable list with the last contact computed by the daemon, open waiting items, the next meeting and a lock for private people, sortable by «давно не говорил» and by name, and a form to add a person.

#### Scenario: People list
- **WHEN** the screen opens with several people
- **THEN** rows show last contact, waiting count, next meeting and the private lock, sorting and search work, and the screen is in both sidebars and ⌘K

### Requirement: Person page
A person page SHALL show other names and emails (editable), privacy, merge and split, facts with sources, the interactions timeline, waiting items and upcoming meetings, with «Добавить заметку» and «Добавить взаимодействие», updated live from `people_changed`, in both themes without axe violations.

#### Scenario: Person page
- **WHEN** a person page is opened, a note and an interaction are added, and the person is merged and split
- **THEN** the page shows the daemon's data, refreshes after each change, and axe finds no violations in light and dark themes

### Requirement: Capture review on the screen
«Записать встречу» SHALL send a phrase to capture and show the proposal; the review SHALL require a choice for ambiguous names (or a new person), allow edits, and accept or reject.

#### Scenario: Capture review
- **WHEN** a phrase about «Иван» with two known Ivans is captured
- **THEN** accept is possible only after choosing one, and a rejected proposal disappears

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
