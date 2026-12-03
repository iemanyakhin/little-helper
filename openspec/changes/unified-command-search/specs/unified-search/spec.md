## ADDED Requirements

### Requirement: Search everything endpoint
`GET /v1/search/all?q=&limit=` SHALL return the groups `people`, `facts`, `threads`, `tasks`, `projects`, `goals`, `workspaces`, `documents` in that order, only those with matches, each with at most `limit` items (default 5), best first, and its `total`. People SHALL match by name or alias with the people resolver's rule; tasks, outcomes and goals only while the productivity module is on; documents come from the file index. An empty query SHALL be 400 `invalid_request`.

#### Scenario: First name finds the person
- **WHEN** «Иван Петров», «Анна Смирнова», the fact «Отчёты пишу по ГОСТ», the task «Позвонить Ивану про договор» and the conversation «Подготовка отчёта Q4» exist and the client searches «Иван», then «отчет»
- **THEN** the first answer has the group `people` first with only «Иван Петров» and the task in `tasks`, and no facts; the second has the fact and the conversation

### Requirement: No misleading fuzzy matches
Search SHALL match only when every query word is a whole word, a case form or the start (two letters or more) of a word of the text, with `ё` = `е`; letters scattered through the text SHALL NOT match.

#### Scenario: Scattered letters find nothing
- **WHEN** the client searches «Ивн», «ван» or «трв» over the data above
- **THEN** no group is returned

#### Scenario: Word starts only
- **WHEN** «Иван» is matched against «Скрыть или показать боковую панель», and «Пет» against «Иван Петров»
- **THEN** the first does not match and the second does

### Requirement: Unified ⌘K
The ⌘K palette SHALL show `search_all` results first, then commands matched by word starts in either keyboard layout, then «Искать «<query>» в документах». A query that finds nothing SHALL be retried in the other layout. ↑/↓ SHALL move the active option and Enter open it. Without `search_all` in the service, commands and the document search SHALL remain.

#### Scenario: ⌘K «Иван»
- **WHEN** the user types «Иван» in ⌘K
- **THEN** the group «Люди» lists «Иван Петров» first, «Дела» lists the task, no command such as «Скрыть или показать боковую панель» is listed, and the document search is last

#### Scenario: Keyboard opens a person
- **WHEN** the user types «Иван», presses ↓ then ↑ and Enter
- **THEN** the active option moves to the task and back, and the person page `#/people/p-ivan` opens

#### Scenario: Wrong layout
- **WHEN** the user types «bdfy»
- **THEN** «Иван Петров» is listed under «Люди» with the note «Раскладка: ищу «иван»»

### Requirement: Accessible palette
The palette input SHALL be a combobox whose `aria-controls` names the listbox and whose `aria-activedescendant`, when set, names an option that exists; axe SHALL report no serious or critical violation on the open palette or on any screen in Simple and Extended modes.

#### Scenario: axe on the open palette and every screen
- **WHEN** the palette is open empty, with «Иван» and with a query that finds nothing, and every screen is opened in both modes in WebKit
- **THEN** every aria reference resolves and axe finds no serious or critical violations
