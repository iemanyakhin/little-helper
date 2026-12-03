# desktop-app Specification

## Purpose
A minimal desktop client for Little Helper on macOS (and Linux) that lets the user talk to the agent and stay in control of its actions without a terminal.

## Requirements

### Requirement: Daemon connection boundary
The app SHALL reach the daemon only from its Rust side: it reads the API token from the data directory, sends requests with it, and forwards thread events to the webview through a Tauri channel. The webview SHALL have no network access to the daemon (CSP without loopback `connect-src`) and SHALL never receive the token.

#### Scenario: Token not exposed
- **WHEN** the webview calls any app command
- **THEN** no command response or event contains the API token

### Requirement: Startup and service
On start the app SHALL check `GET /v1/health`. If the daemon is not reachable it SHALL show a screen explaining that the background service is not running, with a button that installs and starts it (the same behavior as `lh service install`) using the `lhd` binary bundled with or located next to the app, and a retry button. When the service starts, the app SHALL continue to the main window.

#### Scenario: Daemon down then installed
- **WHEN** the app starts with no daemon and the user presses "Start service"
- **THEN** the service is installed, the health check succeeds and the main window opens

#### Scenario: Daemon already running
- **WHEN** the app starts while the daemon is running
- **THEN** the main window opens without the service screen

### Requirement: Main window chat
The main window SHALL list threads (newest first), open a thread's transcript, send a message with the selected model (default model preselected), show the answer as it streams, show tool calls as collapsed one-line items with status, show errors as a banner with the error class, and offer a Stop button while a turn runs. Reopening a thread SHALL show its full journal; reconnecting after a daemon restart SHALL resume from the last received event without duplicates.

#### Scenario: Streamed answer
- **WHEN** the user sends "Привет" in a new thread
- **THEN** the answer appears incrementally and the thread appears at the top of the list

#### Scenario: Stop
- **WHEN** the user presses Stop during an answer
- **THEN** the turn ends, the partial answer stays visible and is marked as stopped

### Requirement: Approval cards
When an `approval_requested` event arrives, the chat SHALL show a card with the tool, risk, details (diff or command) and buttons "Allow", "Deny", "Allow for this thread"; when the event has a `reason` the card SHALL show it. The choice SHALL be sent to the approvals endpoint and the card SHALL show the resolution. Pending approvals SHALL also be shown after reopening the thread.

#### Scenario: Approve a write
- **WHEN** the model calls `fs_write` and the user presses "Allow"
- **THEN** the tool runs, the card shows "allowed", and the chat continues

#### Scenario: Shell command card with reason
- **WHEN** an `approval_requested` for `shell_run` with command `unzip -p budget.xlsx xl/sharedStrings.xml`, working folder `~/Documents/Trip` and a reason arrives
- **THEN** the card title contains the command, the details contain the working folder and the reason text is shown

### Requirement: Shell commands in cards and tool lines
For shell commands the approval card title SHALL contain the command (one line, truncated) and its details the full command and working folder. The collapsed line of a shell tool call SHALL show its command (truncated) and the expanded line the full command and working folder.

#### Scenario: Shell tool line shows the command
- **WHEN** a `shell_read` call with a 300-character command is shown collapsed
- **THEN** the line shows the start of the command ending with «…», and the expanded line shows the whole command and the working folder

### Requirement: Quick ask window
A global shortcut (default ⌥⇧Space, configurable) SHALL open a small always-on-top window with one input; Enter SHALL send the text to a new thread with the default model and stream the answer in that window; Esc SHALL hide it; a link SHALL open the thread in the main window. If the shortcut cannot be registered, the app SHALL say so in settings instead of failing.

#### Scenario: Quick question
- **WHEN** the user presses the shortcut, types "Сколько будет 2+2?" and Enter
- **THEN** the answer streams in the small window and the thread exists in the main window list

### Requirement: Single instance
Starting the app while it is already running SHALL focus the existing main window instead of starting a second instance, and SHALL NOT register the shortcut twice.

#### Scenario: Second launch
- **WHEN** the user launches the app a second time
- **THEN** only one app process exists and its main window is focused

### Requirement: First-run default model
When `default_model` is not set, the main window SHALL ask the user to choose a default model from the models with a usable key or sign-in (preselecting the first such model) and save it via the settings API; the quick ask window SHALL NOT send a message without a model and SHALL instead show "Choose a default model" with a button that opens the main window's model choice.

#### Scenario: Quick ask without default model
- **WHEN** `default_model` is not set and the user sends a question from the quick ask window
- **THEN** no request is sent, and the window shows the "choose a default model" prompt with a button to the main window

### Requirement: Outdated service
The app SHALL compare the running service with its own build on startup, on reconnect, every 30 seconds and after a call the service did not know; a lower API level or a missing feature group means the service is outdated. The daemon's unknown-route 404 SHALL reach the window as `service_outdated` with the update hint, never as a raw `not_found`.

#### Scenario: Outdated service
- **WHEN** the service's health has `api = 1` and no `features`
- **THEN** the health result reports `outdated` with `workspaces` among `missing`
- **AND** a call to a route the service does not know fails with `service_outdated` naming `lh service update`

### Requirement: Outdated service hint
While the service is outdated the app SHALL show one banner «Служба устарела: обновите её — lh service update» with a button that copies `lh service update`; screens that need a missing feature group SHALL show the same hint instead of loading, and screens the service serves SHALL keep working.

#### Scenario: Outdated service banner
- **WHEN** the service lacks some feature groups
- **THEN** the window shows one banner with the update hint and a copy button that copies `lh service update`
- **AND** the «Проекты» screen shows the hint instead of an `unknown route` error while the chat and memory screens work

#### Scenario: Outdated service hint is accessible in both themes
- **WHEN** the banner and a screen hint are shown in the light and dark themes
- **THEN** an axe check finds no serious or critical violations
