# desktop-shell Specification

## Purpose
The desktop app's main window: title bar, sidebar, status bar, the Today, chat and settings screens following prototypes v1, migrated screens and the reachable legacy interface.

## Requirements

### Requirement: Main window shell
The main window SHALL follow the window frame of the approved prototypes v1 (`docs/design/prototypes`, the spec for layout, density and typography): a 40 px title bar, a 220 px sidebar, the screen, and in Extended mode a status bar. Screens SHALL be addressed by hash routes and ⌘K SHALL open every screen. The chat SHALL keep following its thread while another screen is shown.

#### Scenario: Navigate from the sidebar and ⌘K
- **WHEN** the user clicks «Память» in the sidebar, or runs «Настройки» from ⌘K
- **THEN** the Memory or Settings screen is shown and its sidebar item is marked current

#### Scenario: Chat keeps streaming in the background
- **WHEN** an answer is streaming and the user opens Memory and returns to the chat
- **THEN** the answer has kept streaming and the window did not stop following the thread

### Requirement: Title bar
The title bar SHALL hold the macOS window controls and the sidebar toggle (⌘\\) on the left, «Поиск и команды ⌘K» in the middle, and on the right «Нужно решение · N» while N threads wait for an approval and where the default model runs («облако разрешено» or «только на устройстве»). The Simple / Extended switch SHALL be in ⌘K and Settings, not in the title bar.

#### Scenario: Title bar announces a decision
- **WHEN** a thread waits for an approval
- **THEN** the title bar shows «Нужно решение · 1», «Чат» in the sidebar shows 1, and the pill opens that thread with its pending card

#### Scenario: Hide the sidebar
- **WHEN** the user presses ⌘\\
- **THEN** the sidebar is hidden and the toggle says «Показать боковую панель»

### Requirement: Sidebar
The sidebar SHALL list 13 px items: «Сегодня», «Входящие» (with the Inbox count) and «Действия» only while the productivity module is on, a divider, «Чат» (with the threads waiting for a decision), «Память» (with pending memory candidates), in Extended mode the section «Расширенные», and «Настройки» pinned at the bottom. The thread list SHALL be in the chat screen («Разговоры»), not in the sidebar.

#### Scenario: Sidebar of prototypes v1
- **WHEN** the productivity module is on and the mode is Extended
- **THEN** the sidebar lists Сегодня, Входящие, Действия, Чат, Память, the «Расширенные» section with the five Extended screens, and Настройки last; with the module off its three screens are neither in the sidebar nor in ⌘K

### Requirement: Migrated screens keep their behaviour
The chat, approval cards, Memory screen and quick ask window SHALL be built on the design system and SHALL keep the behaviour required by the `desktop-app` and `memory-ui` specifications, verified by their scenarios against a fake of the app commands. The quick ask window SHALL load the new page `quick.html`.

#### Scenario: Approve a write in the new chat
- **WHEN** the model calls `fs_write` and the user presses «Разрешить» on the card
- **THEN** the card shows it was allowed, the tool line runs and the answer continues

#### Scenario: Allow for this thread
- **WHEN** the user presses «Разрешить для этой ветки» and the model writes again in the same thread
- **THEN** the decision `allow_thread` is sent and no second card is shown

#### Scenario: Source link highlights the event
- **WHEN** the user clicks «из разговора» on a fact
- **THEN** the chat opens that thread and highlights the message of the fact's event

### Requirement: Legacy interface reachable
Until the user approves the new screens, the legacy pages SHALL stay unchanged and SHALL open from the ⌘K command «Старый интерфейс»; the component gallery SHALL open from ⌘K «Компоненты». Neither SHALL be in the sidebar.

#### Scenario: Open the legacy interface
- **WHEN** the user runs «Старый интерфейс» from ⌘K
- **THEN** `legacy/index.html` opens and works against the same app commands

### Requirement: Settings page
The Settings page SHALL follow prototype settings.html: a list of sections (Общие, Модули, Модели) and the rows of the selected one. Общие SHALL hold the interface mode and the theme as segmented controls and the quick ask shortcut (changeable, with whether it is registered); Модули the modules from `GET /v1/modules` with a switch per module and per part; Модели the default model (changeable) and each provider's key state.

#### Scenario: Settings sections
- **WHEN** the user opens Settings and chooses «Тёмная» in «Тема»
- **THEN** the sections Общие, Модули, Модели are listed, Общие is shown, and the dark theme is applied

### Requirement: Module switches
The webview SHALL change module flags only through the `set_module` command, which writes `modules.<id>.enabled` or `modules.<id>.<part>` with `PATCH /v1/settings` and rejects other names; a part switch SHALL be disabled while its module is off.

#### Scenario: Toggle the productivity module
- **WHEN** the user turns on «Продуктивность и цели» on the Settings page
- **THEN** `modules.productivity.enabled` is true in the settings, the switch is on, the module's part switches become available and its screens join the sidebar

### Requirement: Screens follow prototypes v1
Every screen SHALL use the layout, metrics and component look of its prototype page (`docs/design/prototypes`): paddings, centred or 1080 px frames, 20 px titles, 13 px section headings, 32 px rows with round checks, cards, underline tabs, segmented controls, tables. A prototype element without daemon data (goals, jobs, backup time) SHALL be left out, never invented. `npm run compare` SHALL show each prototype page beside its screen at 1440×900.

#### Scenario: Tick an action on a prototype row
- **WHEN** the user ticks the round check of a next action on Today
- **THEN** the action is marked done in the daemon and its row is struck through

### Requirement: Today calendar
Today SHALL show «Календарь» under the date line with today's events from `GET /v1/calendar/events` (read-only command `calendar_today`): time range or «весь день», title and location on one line, past events dimmed, a «Сейчас ЧЧ:ММ» line between past and coming events. It SHALL load apart from the actions, so its failure never hides them. Free-time hints SHALL not be shown (the API gives none).

#### Scenario: Calendar states
- **WHEN** no calendar account is connected, or the read fails, or it succeeds empty, or it is stale with cached events, or stale with nothing cached
- **THEN** Today shows `lh calendar connect eventkit`, «Календарь не прочитан», «Событий нет», the events with «может быть устаревшим», or «Календарь не прочитан», respectively; «Событий нет» appears only after a successful read

### Requirement: Today brief
Today SHALL show a compact «Утренняя сводка» with today's latest brief (`GET /v1/briefs/today`, read-only command `brief_today`) and its time, and nothing before the first brief of the day.

#### Scenario: Long brief collapsed
- **WHEN** today's brief is longer than 280 characters
- **THEN** «Утренняя сводка» shows its first three lines and «Показать полностью» opens the whole text

### Requirement: Chat activity and meta lines
The chat SHALL show consecutive tool calls of a turn as one collapsed activity line («Искал в памяти · Прочитал файл — 2 шага, 0,2 с»), answers with paragraphs, lists and bold, and a meta line under the last answer of a turn with «Использованы факты (N)»; Extended mode SHALL add model · tokens in → out · duration and the thread's token total. The composer SHALL be the compact one of the prototype: model, send ⏎, or «Стоп Esc» while an answer runs.

#### Scenario: Activity line and meta line
- **WHEN** a turn used one memory fact, called `memory_search` and `fs_read`, and answered with a numbered list
- **THEN** one activity line names both steps, the answer shows a list with bold text and «Использованы факты (1)»; in Extended mode the meta line reads «chatgpt/gpt-6-luna · 2 310 → 640 ток. · … с»

#### Scenario: Esc stops an answer
- **WHEN** an answer is running and the user presses Esc in the composer
- **THEN** the turn is stopped

### Requirement: Status bar
The Extended status bar SHALL show «lhd работает», the default model, the number of running answers, today's spend and the number of memory facts, each only when the daemon reports it.

#### Scenario: Status bar shows only reported figures
- **WHEN** the mode is Extended, the daemon reports two facts and today's cost 0,41 $
- **THEN** the status bar shows «lhd работает», the default model, «сегодня 0,41 $» and «память: 2 факта»; without prices no spend is shown

### Requirement: Live Today calendar
Today's calendar block SHALL reload when the daemon announces `calendar_changed`, when the window gets focus and the last load is older than a minute, and on a small «Обновить» button in the block, which asks the daemon to re-read the calendars (`POST /v1/calendar/sync`) and then reloads; while it runs the button is disabled.

#### Scenario: Calendar refreshes on event, focus and button
- **WHEN** the daemon announces `calendar_changed`, or the window gets focus two minutes after the last load, or «Обновить» is pressed
- **THEN** Today shows the calendar as the daemon now reads it; a focus within a minute of the last load does not reload
