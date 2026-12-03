# desktop-projects Specification

## Purpose
Projects in the desktop app: the projects list, the project page, and the new-project and add-folder dialogs.

## Requirements

### Requirement: Projects in the desktop app
The sidebar SHALL have «Проекты». The projects screen SHALL list workspace projects (name, template, path, git state, last opened) with «Новый проект» and «Добавить папку», and an empty state explaining what a project is.

#### Scenario: Projects list
- **WHEN** the app shows the projects screen with one project and with none
- **THEN** the first lists its name and path, the second shows the empty state with «Новый проект»

### Requirement: Project page
The project page SHALL show the path, template, git branch, clean or changed and remote, buttons «Открыть в Finder», «Терминал», «VS Code» (the path taken from the daemon), the project's memory facts, linked outcomes («Результаты») with open actions, goals, threads and pending post-create commands with «Выполнить»/«Отменить».

#### Scenario: Project page overview
- **WHEN** the app shows a project with a dirty git state, one fact, one outcome with an open action, a goal and a thread
- **THEN** the page shows the path, «Есть изменения», the fact, the outcome with its action, the goal and the thread, and «Открыть в Finder» calls the open command with the project's id and target `finder`

### Requirement: New project and add folder dialogs
«Новый проект» SHALL let the user pick a template (built-in and saved, with descriptions), enter the name, see the location pre-filled with the template's suggestion or `projects.root`, fill the template variables (prompt, default) and see the post-create commands with an unchecked «Выполнить после создания»; «Создать» sends the request. «Добавить папку» SHALL take a path, show the plan (files to add under `.lh/`, facts to import, «файлы проекта не меняются») and register on «Добавить».

#### Scenario: Create from the dialog
- **WHEN** the user picks `documents`, types «Отчёт» and creates
- **THEN** the request has template `documents`, name «Отчёт», location `~/Documents/Little Helper`, no post-create approval, and the new project page opens

#### Scenario: Add folder shows the plan first
- **WHEN** the user enters a folder path and asks for the plan, then confirms
- **THEN** the first request has no `confirm` and the plan lists `.lh/project.yaml`; the second has `confirm: true`

#### Scenario: Projects screens are accessible in both themes
- **WHEN** the projects list and a project page are rendered in light and dark themes
- **THEN** axe reports no violations
