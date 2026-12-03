# desktop-search Specification

## Purpose
The search screen and ⌘K search mode of the desktop app: results from the file index grouped by file with locators, filters, opening indexed files, and the index panel in Extended mode.

## Requirements

### Requirement: Search screen
The desktop app SHALL have a «Поиск» screen (`#/search[/<query>]`, a sidebar entry after «Память», ⌘K «Поиск по документам») with a focused search field, type and project filters, and results grouped by file: name, folder, projects and up to three hits with locator label and a snippet with matched words marked. Without a query it SHALL say how many files the index holds; without matches it SHALL say so.

#### Scenario: Sidebar entry opens the search screen
- **WHEN** the user clicks «Поиск» in the sidebar
- **THEN** the screen «Поиск по документам» opens with the field focused and the index summary «В индексе 4 файла из 2 папок»

#### Scenario: Results grouped by file with locators
- **WHEN** the user searches «итоговый бюджет»
- **THEN** «Бюджет.xlsx» and «Заметки.md» are listed as two groups, the first hit shows `Лист1!A4` with «Итоговый» marked, the status says «Найдено в 2 файлах», and the route becomes `#/search/<query>`

#### Scenario: Filter by type and project
- **WHEN** the user picks «PDF», then «Все» with the project «Аналитика продаж Q4» and the query «тариф»
- **THEN** the searches carry `kinds: [pdf]`, then `project: ws-q4`, and the presentation hit `слайд 2 › «Содержимое»` is shown with the project badge

#### Scenario: Nothing found says so
- **WHEN** a query matches nothing
- **THEN** the screen says «Ничего не нашлось…»

### Requirement: ⌘K search mode
With two or more characters typed, the ⌘K palette SHALL offer «Искать «<query>» в документах» after the commands; choosing it SHALL open the Search screen with that query.

#### Scenario: ⌘K search mode sends the typed words to the search
- **WHEN** the user types «итоговый бюджет» in ⌘K and chooses «Искать «итоговый бюджет» в документах»
- **THEN** the Search screen opens with the field filled and the two result groups

### Requirement: Open and reveal only indexed files
«Открыть» SHALL open the file in its default app and «Показать в Finder» SHALL reveal it, through app commands that open only a path the daemon confirms as an indexed file, with a fixed program and the path as one argument; relative paths and `..` SHALL be refused.

#### Scenario: Open file and reveal in Finder
- **WHEN** the user clicks «Открыть» and «Показать в Finder» on «Бюджет.xlsx»
- **THEN** the app calls `search_open` with the file's path, `reveal: false` then `true`

#### Scenario: Open and reveal only indexed files
- **WHEN** the app command is asked to open an indexed file, `/etc/hosts`, a relative path and a path with `..`
- **THEN** only the indexed file reaches the opener (with `open -R` for reveal on macOS), the others fail before any program starts

### Requirement: Index panel in Extended mode
In Extended mode the Search screen SHALL show the index state (ready, indexing with progress, off, unavailable), files, chunks, size and whether it watches for changes, the folders with their source and file counts, a way to add a folder and remove an added one, «Перестроить», and files that failed to read; Simple mode SHALL not show the panel.

#### Scenario: Extended mode shows the index status
- **WHEN** the Search screen is open in Extended mode and the user adds `~/Documents/Отчёты`, removes a folder and clicks «Перестроить»
- **THEN** the panel shows «Готов», «4 файла», «следит за изменениями» and the folders, and the app calls `index_add_root`, `index_remove_root` and `index_rebuild`

#### Scenario: Simple mode hides the index panel
- **WHEN** the Search screen is open in Simple mode
- **THEN** no index panel is shown

### Requirement: Accessible in both themes
The Search screen, its results and the index panel SHALL have no serious or critical axe violations in the light and dark themes.

#### Scenario: Search screen is accessible in both themes
- **WHEN** the WebKit e2e run opens search results through ⌘K, filters them and shows the Extended panel in each theme
- **THEN** axe reports no serious or critical violations
