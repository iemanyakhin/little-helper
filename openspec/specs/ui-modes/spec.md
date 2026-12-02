# ui-modes Specification

## Purpose
Simple and Extended modes of the desktop app: the persisted mode, Extended-only screens (activity, models and cost, permissions, MCP log, memory debug) and the Inbox, Actions and Today screens.

## Requirements

### Requirement: Mode persisted in settings
The desktop app SHALL take the Simple/Extended mode from `ui.mode` in the daemon settings when the main window starts and SHALL write every change of the mode (header switch, Settings page, ⌘K) with the `set_ui_mode` app command, which patches only `ui.mode`. A local copy MAY be shown before the daemon answers; the daemon value wins.

#### Scenario: Mode follows the settings
- **WHEN** the settings say `ui.mode: extended` and the window starts with a local copy saying `simple`
- **THEN** the window switches to Extended mode once the settings are read

#### Scenario: Switching writes the setting
- **WHEN** the user turns on «Расширенный режим» in the header
- **THEN** `set_ui_mode` is called with `extended` and the settings hold `ui.mode: extended`

### Requirement: Extended-only screens
In Extended mode the sidebar SHALL show a section with «Активность», «Модели и расход», «Разрешения», «Журнал MCP» and «Отладка памяти»; in Simple mode the section SHALL be hidden, but ⌘K SHALL open these screens in both modes. Switching the mode SHALL only add or remove elements, never move existing ones, and approvals SHALL not depend on the mode.

#### Scenario: Section only in Extended mode
- **WHEN** the mode is Simple
- **THEN** the sidebar has no «Активность» item, and running «Активность» from ⌘K still opens the screen

### Requirement: Activity screen
The Activity screen SHALL list recent turns from `GET /v1/activity` (time, thread, model, status, tool calls, tokens, cost when priced) and SHALL show, for the selected turn, its trace: the turn's journal events with tool arguments and results, durations, approvals and errors.

#### Scenario: Open a trace
- **WHEN** the user selects a finished turn that called `fs_write`
- **THEN** the trace shows the `fs_write` call with its arguments, its approval and its result

### Requirement: Models and cost screen
The Models and cost screen SHALL show each provider with its key state and models, and the usage report for a chosen period (7, 30 or 90 days): totals, a table per model (turns, input and output tokens, cost or «нет цены») and a per-day chart with a text alternative.

#### Scenario: Cost per model
- **WHEN** the usage report has a priced and an unpriced model
- **THEN** the table shows the cost of the first and «нет цены» for the second, and the total is the priced sum

### Requirement: Permissions screen
The Permissions screen SHALL show, read-only, each tool with its risk and resulting policy (runs without asking, asks, always asks), its module and whether it is active, and the thread-wide approvals in force with a «Отозвать» button that calls `revoke_grant` and removes the row.

#### Scenario: Revoke allow-for-thread
- **WHEN** the user presses «Отозвать» on the `fs_write` grant of a thread
- **THEN** `revoke_grant` is called for that thread and tool and the grant disappears from the list

### Requirement: MCP log screen
The MCP log screen SHALL list the entries of `GET /v1/mcp/log` (time, client, tool, query, number of results), newest first, with a filter by client.

#### Scenario: Requests of external clients
- **WHEN** Claude searched the memory and Cursor proposed a fact
- **THEN** both requests are listed with client, tool, query and result count, and filtering by Cursor leaves one row

### Requirement: Memory debug screen
The Memory debug screen SHALL run a memory search for a query with `memory_search` (optionally including past versions) and SHALL show each result's rank, fused score, whether it is current, kind and text; it SHALL offer reindexing with `memory_reindex` and report the number of indexed facts.

#### Scenario: Search with scores
- **WHEN** the user searches «Шарик»
- **THEN** the matching facts are listed best first with their scores

### Requirement: Inbox screen
The app SHALL have an «Входящие» screen in both modes listing Inbox items from `GET /v1/inbox` as the cards of prototype inbox.html (the captured text, then «Предложение агента» with the action and its date and context chips); the user SHALL be able to ask for a suggestion, accept, edit or reject it, and accept all complete cards at once. Extended mode SHALL add the suggesting model, the reason and the resolved due date.

#### Scenario: Accept a suggestion
- **WHEN** an Inbox item has a suggestion «Позвонить в банк» and the user presses «Принять»
- **THEN** `inbox_accept` is called, the item leaves the list and the action appears under its context on the Actions screen

### Requirement: Split cards in the Inbox
A split card (add-clarify-split) SHALL show every part with its own context, date and warnings. «Принять» SHALL accept all parts in one call; editing a part SHALL send `parts: [{part: N, edit}]`; «Убрать эту часть» SHALL reject only that part (`part: N`); an incomplete card SHALL carry a warning and be left out of «Принять все предложения».

#### Scenario: Accept a split card
- **WHEN** a card has two parts and the user presses «Принять все 2»
- **THEN** one `inbox_accept` call creates both actions

#### Scenario: Edit one part
- **WHEN** the user edits part 2 of a split card and saves
- **THEN** `inbox_accept` is called with `parts: [{part: 2, edit: {next_action}}]`

#### Scenario: Reject one part
- **WHEN** the user presses «Убрать эту часть» on part 1
- **THEN** `inbox_reject` is called with `part: 1` and the card keeps part 2

#### Scenario: Incomplete card left out of accept all
- **WHEN** one card is incomplete and the user presses «Принять все предложения»
- **THEN** the other cards are accepted and the incomplete card stays with its warning

### Requirement: Actions screen
The app SHALL have a «Действия» screen in both modes listing next actions from `GET /v1/tasks` grouped by context, with a context filter and the Waiting and Someday lists; ticking an action SHALL mark it done (`POST /v1/tasks/{id}/complete` through `task_complete`). Extended mode SHALL show them as a table with due date, energy, estimate and creation date.

#### Scenario: Context filter
- **WHEN** the user picks «@дом» in the context filter
- **THEN** only the actions of that context are listed

#### Scenario: Actions table in Extended mode
- **WHEN** the mode is Extended and there are two next actions
- **THEN** the Actions screen shows a table with both and their energy and estimate

### Requirement: Today screen
The app SHALL have a «Сегодня» screen in both modes with the Inbox count, the next actions ranked by the daemon (`GET /v1/now`, through the `tasks_now` command) in the daemon's order, stalled projects and waiting items; the app SHALL NOT rank actions itself. Extended mode SHALL show the daemon's reasons for each action.

#### Scenario: Today counts
- **WHEN** the Inbox has two items, one next action is due today, another has no date and a project is stalled
- **THEN** Today shows «Во входящих 2», calls `tasks_now`, lists the due action first and shows the stalled project

#### Scenario: Tick an action done
- **WHEN** the user ticks a ranked action on Today
- **THEN** `task_complete` is called for it and the row is shown done

#### Scenario: Extended today shows why an action is ranked
- **WHEN** the mode is Extended and an overdue action is ranked
- **THEN** its row shows «просрочено» and the reason «срок прошёл …»
