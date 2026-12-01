## ADDED Requirements

### Requirement: Main window shell
The main window SHALL show one shell: a sidebar with «Новый чат», «Чат», «Память» (with the number of pending memory candidates), «Настройки», the thread list (newest first) and «Старый интерфейс»; a header with the ⌘K command palette and the mode switch. Screens SHALL be addressed by hash routes, and ⌘K SHALL open every screen of the sidebar. The chat SHALL keep following its thread while another screen is shown.

#### Scenario: Navigate from the sidebar and ⌘K
- **WHEN** the user clicks «Память» in the sidebar, or runs «Настройки» from ⌘K
- **THEN** the Memory or Settings screen is shown and its sidebar item is marked current

#### Scenario: Chat keeps streaming in the background
- **WHEN** an answer is streaming and the user opens Memory and returns to the chat
- **THEN** the answer has kept streaming and the window did not stop following the thread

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
Until the user approves the new screens, the legacy pages SHALL stay unchanged and SHALL open from the sidebar link and the ⌘K command «Старый интерфейс».

#### Scenario: Open the legacy interface
- **WHEN** the user clicks «Старый интерфейс»
- **THEN** `legacy/index.html` opens and works against the same app commands

### Requirement: Settings page
The Settings page SHALL show the default model (changeable), each provider's key state, the quick ask shortcut (changeable, with whether it is registered), the modules from `GET /v1/modules` with a switch per module and per part, and the mode and theme. The webview SHALL change module flags only through the `set_module` command, which writes `modules.<id>.enabled` or `modules.<id>.<part>` with `PATCH /v1/settings` and rejects other names; a part switch SHALL be disabled while its module is off.

#### Scenario: Toggle the productivity module
- **WHEN** the user turns on «Продуктивность и цели» on the Settings page
- **THEN** `modules.productivity.enabled` is true in the settings, the switch is on and the module's part switches become available
