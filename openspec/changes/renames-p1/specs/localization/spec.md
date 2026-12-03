## ADDED Requirements

### Requirement: Plain names for screens and actions
Russian texts of the app, the CLI and the bot SHALL use the names of UX research §2.4: «разговор» (not «ветка»), «Итоги недели» for the weekly review, «Система», «Навыки и подключения», «Доступ других ассистентов», «Поиск по памяти: отладка», «Журнал работы», «Дела», «Больше не учитывать» and «Удалить навсегда…» for facts, «Предложено запомнить», «Только для моделей на этом Mac», «Записать встречу или разговор», and «О проекте» for the project overview.

#### Scenario: Renamed terms
- **WHEN** the app shows an approval card, the Extended screens, a fact's menu and the weekly review, and the daemon writes the review intro
- **THEN** the card offers «Разрешать в этом разговоре», the tabs are named «Журнал работы» … «Поиск по памяти: отладка», the menu has «Больше не учитывать» and «Удалить навсегда…», and the intro starts with «Итоги недели»
