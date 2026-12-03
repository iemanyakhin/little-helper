## ADDED Requirements

### Requirement: Update the service from the app
When the running service is older than the app, the app SHALL show a banner with «Обновить службу». The button SHALL first show an explanation of the macOS Keychain prompt and do nothing until the person continues; the update SHALL then replace the service binary as `lh service update` does (signing an ad-hoc build), restart the service, report the steps copy, restart, check, and end with the new version. A running turn SHALL be waited for before the update starts.

#### Scenario: Update from the banner
- **WHEN** the service lacks features of the app and the person presses «Обновить службу», then «Продолжить»
- **THEN** no update runs before «Продолжить»; the steps copy → restart → check are reported, the pinned binary is the new build, the dialog says «Служба обновлена до …» and the banner disappears; a second update with the same build reports nothing changed

#### Scenario: Update without an installed service
- **WHEN** the app updates while no service definition exists
- **THEN** nothing is copied and the error code is `not_installed`

### Requirement: No Terminal for an outdated service
A screen whose feature the service lacks SHALL show the update text and the same button instead of a Terminal command, and its menu item SHALL carry a «needs update» mark.

#### Scenario: Screen needing a missing feature
- **WHEN** the service lacks `workspaces` and «Проекты» is opened
- **THEN** the screen says it appeared in a newer service version, offers «Обновить службу», shows no `lh` command, and the menu has the «Нужно обновление службы» mark

### Requirement: Service section in Settings
Settings SHALL have «Служба и обновления» with the state and versions of the service and the app, the update button when outdated, and technical details only in Extended mode.

#### Scenario: Update from Settings
- **WHEN** the service is outdated and the person updates it from «Служба и обновления»
- **THEN** the badge changes from «есть обновление» to «актуальна»
