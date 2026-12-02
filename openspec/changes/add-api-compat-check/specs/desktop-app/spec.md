## ADDED Requirements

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
