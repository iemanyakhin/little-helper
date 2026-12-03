## MODIFIED Requirements

### Requirement: Extended-only screens
In Extended mode the sidebar SHALL show one item «Система» whose screen has the tabs «Журнал работы», «Модели и расход», «Разрешения», «Навыки и подключения», «Доступ других ассистентов» and «Поиск по памяти: отладка»; each tab is the screen's own route (`#/activity`, `#/models`, `#/permissions`, `#/extensions`, `#/mcp`, `#/memdebug`). In Simple mode the item SHALL be hidden, but ⌘K SHALL open these screens in both modes. Switching the mode SHALL only add or remove elements, never move existing ones, and approvals SHALL not depend on the mode.

#### Scenario: Section only in Extended mode
- **WHEN** the mode is Simple
- **THEN** the sidebar has no «Система» item, running «Журнал работы» from ⌘K still opens the screen, and switching to Extended adds «Система» with the six tabs while the other items keep their order
