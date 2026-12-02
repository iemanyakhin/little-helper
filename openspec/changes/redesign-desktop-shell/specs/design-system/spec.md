## MODIFIED Requirements

### Requirement: Desktop app serves the new UI
The Tauri app SHALL embed the built UI (`apps/desktop/ui/dist`): the main window loads `index.html` and the quick ask window loads `quick.html`, both built on the design system. The legacy pages SHALL stay in the build unchanged and reachable through «Старый интерфейс» until the user approves the new screens; `open-thread` and `choose-model` events from the quick ask window SHALL open the thread or the model choice in the new main window. The built UI SHALL run under the app's Content Security Policy without violations.

#### Scenario: Legacy chat reachable
- **WHEN** the user runs «Старый интерфейс» from ⌘K in the new shell
- **THEN** the legacy chat page `legacy/index.html` opens

#### Scenario: Open a thread from quick ask
- **WHEN** the shell receives `open-thread` with a thread id
- **THEN** the new chat opens that thread (`#/chat/<id>`)

#### Scenario: UI under the app CSP
- **WHEN** the built UI is served with the CSP from `tauri.conf.json` and the gallery and the migrated screens are opened in WebKit
- **THEN** the pages log no CSP violations or errors
