## Why

UX research §2.4 (backlog P1-3): several names were jargon or near-homonyms («Расширенные»/«Расширения», «ветка», «Журнал MCP», «Забыть»/«Стереть», «Добавить взаимодействие», «Обзор» used twice).

## What Changes

App, CLI and Telegram texts (UI strings and the lh-core catalog):
- «Разрешить для этой ветки» → «Разрешать в этом разговоре» (plus «Разрешать в этом проекте»); CLI and Telegram already say «разговор» (change undoable-actions, telegram-ux-p1).
- «Еженедельный обзор»/«Обзор» → «Итоги недели» (menu, review intro, module part and job); the project page section «Обзор» → «О проекте».
- «Расширенные» → «Система»; «Расширения» → «Навыки и подключения»; «Журнал MCP» → «Доступ других ассистентов»; «Отладка памяти» → «Поиск по памяти: отладка»; «Активность» → «Журнал работы»; «Действия» → «Дела».
- «Забыть» → «Больше не учитывать» (also the approval title and the tool name); «Стереть» → «Удалить навсегда…».
- «Предложено» → «Предложено запомнить»; «Сделать приватным» → «Только для моделей на этом Mac»; «облако разрешено» → «Облачные модели: можно», «только на устройстве» → «Только на этом Mac».
- «Добавить взаимодействие» → «Записать встречу или разговор».

## Capabilities

### Modified Capabilities
- `localization`: the renamed terms.

## Impact

`apps/desktop/ui/src/strings.ts`, `lib/{review,extensions,people,workspaces}.ts`, `app/commands.ts`, `crates/lh-core/src/i18n/catalog.rs`, `crates/lh-core/src/tool_names.rs`, the generated UI catalog, tests that read these texts.
