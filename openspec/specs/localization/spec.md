# localization Specification

## Purpose
The UI language setting and the message catalog that make approval cards, clarify questions, module texts, error hints, bot replies, the brief and the CLI follow `ui.language` (Russian by default).

## Requirements

### Requirement: UI language setting
The settings document SHALL have `ui.language` with values `ru` and `en`, default `ru`. It SHALL be changeable through `PATCH /v1/settings` and `lh settings set`, apply without a restart, and reject any other value.

#### Scenario: Switch the language
- **GIVEN** a daemon with default settings
- **WHEN** a client sends `PATCH /v1/settings {"ui": {"language": "en"}}`, then `{"ui": {"language": "de"}}`
- **THEN** the first request succeeds and later texts are English, and the second is refused with 400

### Requirement: Message catalog
User-facing texts SHALL come from one catalog of keys with a Russian and an English text each, with named placeholders that are the same in both languages. Machine-readable values (ids, error codes, JSON keys, list ids, log lines) SHALL NOT be localized.

#### Scenario: Catalog is complete
- **WHEN** the catalog is checked
- **THEN** every key is unique, both texts are non-empty, both use the same placeholders, and Russian texts are in Cyrillic

### Requirement: Approval cards in the UI language
Approval descriptions of write tools (settings change, Inbox add and processing, task add and update, goal check-in and reflection, memory remember and forget) SHALL be written in `ui.language` at the time the approval is requested.

#### Scenario: Approval follows the language
- **GIVEN** `ui.language: en` and an agent turn that completes a task
- **WHEN** the approval is requested
- **THEN** it reads «Complete task: …»; after the language is set to `ru`, the next approval for adding a task reads «Добавить задачу: …» with Russian field labels

#### Scenario: Module toggle card
- **WHEN** the assistant proposes `modules.productivity.enabled = true` with the default language
- **THEN** the card starts with «Изменить настройки:» and lists «Включается: Продуктивность и цели», the Russian screen titles and «При выключении все данные сохраняются»

### Requirement: Clarify questions in the UI language
Ambiguous date resolutions SHALL carry a question key and render the question in the requested language.

#### Scenario: Question in both languages
- **WHEN** «в следующий четверг» is ambiguous on a Tuesday
- **THEN** the Russian question is «Ближайший или тот, что на следующей календарной неделе?» and the English one «This coming one or the one in next calendar week?»

### Requirement: Module texts in the UI language
Module, part, screen and job titles and module descriptions SHALL be shown in `ui.language` in `GET /v1/modules`, in approval cards and in the off-module prompt line; module ids stay as they are.

#### Scenario: Module titles in both languages
- **WHEN** modules are listed with `ui.language` `ru`, then `en`
- **THEN** the productivity module is «Продуктивность и цели», then «Productivity and goals», with the same id

### Requirement: Error hints in the UI language
Errors with codes `module_disabled` and `no_model` SHALL carry a message in `ui.language` that says how to fix the problem; the code SHALL NOT change.

#### Scenario: Module off hint
- **GIVEN** the productivity module is off
- **WHEN** a client creates a task with the default language, then with `ui.language: en`
- **THEN** both answers are 409 `module_disabled`; the first message starts «Модуль «Продуктивность и цели» или нужная его часть выключены», the second «The «Productivity and goals» module or the needed part of it is off»

### Requirement: Bot replies and brief in the UI language
Telegram bot replies and the plain morning brief SHALL be written in `ui.language`, and the brief model SHALL be asked to write in that language.

#### Scenario: Bot replies
- **WHEN** an item is captured from Telegram with `ru`, then `en`
- **THEN** the reply is «Во «Входящих»: …», then «In the Inbox: …»; an empty Inbox is «Во «Входящих» пусто.» / «The Inbox is empty.»

#### Scenario: Brief text
- **WHEN** a quiet-day brief is rendered in `ru` and in `en`
- **THEN** the texts contain «тихий день» and «a quiet day»

### Requirement: CLI in the UI language
Human output of `lh capture`, `lh inbox`, `lh actions`, `lh projects`, `lh waiting`, `lh someday`, `lh done`, `lh brief`, `lh module`, `lh settings set`, `lh telegram` and `lh goals` SHALL be in the language from the daemon's settings, with `LH_LANG=ru|en` overriding it; `--json` output SHALL NOT change.

#### Scenario: CLI follows the setting
- **WHEN** the user runs `lh settings set ui.language en` and `lh module enable productivity`
- **THEN** the output says «Turned on: Productivity and goals», `lh module list` shows `productivity  on`, and `lh module list --json` has the same ids as before with English titles

#### Scenario: Russian by default
- **WHEN** the user runs `lh capture купить молоко завтра` with default settings
- **THEN** the output says «Сохранено во «Входящие»» and «предполагаемый срок:», and with `LH_LANG=en` «Captured to Inbox» and «suggested date:»
