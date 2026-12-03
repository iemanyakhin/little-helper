## MODIFIED Requirements

### Requirement: People list
The desktop app SHALL show the people list as the «Люди» tab of «Память» (route `#/people`, also in ⌘K): a searchable list with the last contact computed by the daemon, open waiting items, the next meeting and a lock for private people, sortable by «давно не говорил» and by name, and a form to add a person. Capture proposals SHALL wait behind one banner «Предложено записать: n …» whose «Разобрать» shows them; the capture box SHALL open from «Записать встречу или разговор».

#### Scenario: People list
- **WHEN** the screen opens with several people
- **THEN** rows show last contact, waiting count, next meeting and the private lock, sorting and search work, and the screen is the «Люди» tab of Memory and in ⌘K

#### Scenario: Proposals behind a banner
- **WHEN** the list opens with one capture proposal
- **THEN** the banner says «Предложено записать: 1 встреча или разговор» and the proposal card appears only after «Разобрать»

### Requirement: Person page
A person page SHALL read first: header with the last contact and contact count, «Подготовиться к встрече» for persons, «Записать встречу или разговор» and a menu «…» with «Изменить» and «Объединить с…»; then facts with sources («+ Факт» adds one), the interactions timeline, waiting items and upcoming meetings. Other names and emails, privacy, split, «Это дубль» and deleting records SHALL appear only after «Изменить». The page SHALL update live from `people_changed`, in both themes without axe violations.

#### Scenario: Person page
- **WHEN** a person page is opened, a note and an interaction are added, and the person is merged and split
- **THEN** the page shows the daemon's data, refreshes after each change, and axe finds no violations in light and dark themes

#### Scenario: Person page reads first
- **WHEN** a person page opens
- **THEN** it has no form, no note field and no delete buttons until a button asks for them

## ADDED Requirements

### Requirement: Meeting brief on the person page
«Подготовиться к встрече» SHALL show the daemon's brief (`person_prepare`): the model's summary when present, the meeting, «Что известно», «Чего ждём», «Последние разговоры» with chat links, «Что можно обсудить», which model wrote the summary or the daemon's note, «Продолжить в чате» and «Скрыть сводку».

#### Scenario: Prepare for a meeting in the app
- **WHEN** the user presses «Подготовиться к встрече» on a non-private person, and on a private one
- **THEN** the first brief shows the summary and the sections with the model's name; the second shows the note «человек личный…» and no summary
