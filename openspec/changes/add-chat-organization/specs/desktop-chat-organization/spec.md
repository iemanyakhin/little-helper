## ADDED Requirements

### Requirement: Chat list
The chat screen SHALL show a list of conversations beside the chat (prototype v2 `chat.html`) with «Новый чат» (⌘N): «Закреплённые» first, then one group per workspace project and «Без проекта» last; a row shows the title, the project (outside its group), the last update time, the model in Extended mode, and a «Telegram» badge on the bot's day threads. The list SHALL follow `threads_changed`.

#### Scenario: Groups threads by project, «Без проекта» last, pinned on top, Telegram badge
- **WHEN** the user has a pinned thread, a thread in «Отчёт», a Telegram day thread without a project and an archived thread
- **THEN** the list shows «Закреплённые», «Отчёт», «Без проекта» in that order, the Telegram thread has the badge, and the archived one is only counted in «Архив (1)»

### Requirement: Chat search, archive and filter
The list SHALL have a search field «Найти в разговорах…» (titles and text, with the matching text under the title), «Архив (n)» that opens the archive with «Все разговоры» to return, and in Extended mode a project filter.

#### Scenario: Archive view lists archived threads and «Вернуть из архива» brings one back
- **WHEN** the user opens the archive and chooses «Вернуть из архива» in a thread's «…»
- **THEN** the toast says «Вернул из архива: «…»» and the thread is back in its project's group

#### Scenario: Search finds words in titles and messages and shows where
- **WHEN** the user types «ОЛЕГА» and a message of «Смета кухни» mentions Олег
- **THEN** only that thread is listed, with the matching message under its title; a query without hits says «По «…» разговоров нет. Ищу в названиях и тексте.»

#### Scenario: The project filter is in Extended mode only
- **WHEN** the chat is shown in Simple mode, then in Extended mode with the filter set to «Отчёт»
- **THEN** Simple mode has no filter, and in Extended mode only the threads of «Отчёт» are listed

### Requirement: Thread menu
Each row and the chat header SHALL have a «…» menu: «Переименовать» (in place, Enter saves, Esc cancels), «Переместить в проект…» (projects and «Без проекта», the current one checked), «Закрепить»/«Открепить», «В архив» and «Удалить» («можно отменить»); an archived thread offers «Вернуть из архива» and «Удалить».

#### Scenario: Rename in place, with undo
- **WHEN** the user renames «Смета кухни» to «Кухня: смета» from the row's «…»
- **THEN** the list shows the new title and the toast «Переименован» offers «Отменить»

#### Scenario: Pin moves the thread to «Закреплённые»
- **WHEN** the user pins a thread
- **THEN** it is listed under «Закреплённые»

#### Scenario: Move to another project
- **WHEN** the user moves «Смета кухни» from «Отчёт» to «little-helper»
- **THEN** the toast says «Перемещён в «little-helper»» and the thread is in that group

### Requirement: Undo of thread actions
Rename, move and archive SHALL toast with «Отменить». Delete SHALL toast «Удалено» with «Отменить», which restores the thread and reopens it when it was open; deleting the open thread SHALL open another one.

#### Scenario: Archive takes the thread out of the list
- **WHEN** the user archives a thread
- **THEN** it leaves the list and «Архив» counts it

#### Scenario: Delete shows «Удалено · Отменить», and undo restores the thread
- **WHEN** the user deletes the open thread and presses «Отменить» in the toast
- **THEN** the chat moves to another thread, then the deleted one is restored, listed and open again

### Requirement: Chat header
The chat header SHALL show the title, «в архиве» for an archived thread, a project chip (a click picks another project or «Без проекта»; before the first message it picks the new chat's project), «Новый чат» and «…».

#### Scenario: The project chip shows the project and changes it
- **WHEN** the user opens a thread without a project and picks «Отчёт» in the chip
- **THEN** the thread moves to «Отчёт» and the chip says «Отчёт»

#### Scenario: Header «…» renames the open thread
- **WHEN** the user renames the open thread from the header's «…»
- **THEN** the header shows the new title

### Requirement: New chats in a project
A chat started from a project SHALL inherit it: the header's «Новый чат» in a project's thread, a project group's «+», and «Новый чат», ⌘N or ⌘K «Новый чат» on a project page open `#/chat/new/<project>`; its empty state names the project and its first message links the thread to it. A plain «Новый чат» has no project. ⌘K SHALL offer «Архив разговоров».

#### Scenario: «Новый чат» in a project thread starts the next chat in the same project
- **WHEN** the user presses «Новый чат» in a thread of «Отчёт» and sends a message
- **THEN** the empty chat says «Новый разговор в проекте «Отчёт»» and the new thread is linked to «Отчёт» before the message is sent

#### Scenario: A project group's «+» starts a chat in that project
- **WHEN** the user presses «+» on the group «Отчёт»
- **THEN** a new chat in «Отчёт» opens

#### Scenario: ⌘N on a project page starts the chat in that project
- **WHEN** the user presses ⌘N on the page of «Отчёт»
- **THEN** a new chat in «Отчёт» opens

#### Scenario: A plain «Новый чат» has no project
- **WHEN** the user presses the list's «Новый чат» while a project thread is open
- **THEN** the new chat's chip says «Без проекта»

### Requirement: Project page conversations
The project page SHALL open on a tab «Разговоры» listing the project's threads that are neither archived nor deleted (pinned first): title, last message time, model («ChatGPT · облако» / «На этом Mac» in Simple mode, the address in Extended), and «…». An empty project SHALL offer «Новый чат» in it. The rest of the page SHALL be under «О проекте»; pending post-create commands stay above the tabs.

#### Scenario: Lists the project's threads with time and model; «Новый чат» starts there
- **WHEN** the user opens the page of «Отчёт» with two threads and presses «Новый чат»
- **THEN** the table «Разговоры» has columns «Разговор», «Последнее сообщение», «Модель», «Действия» and both threads, and a new chat in «Отчёт» opens

#### Scenario: An empty project offers its first chat
- **WHEN** a project has only an archived thread
- **THEN** the tab says «В проекте пока нет разговоров» with «Новый чат»

### Requirement: Chat organization is accessible in both themes
The chat list, its menus, the deleted toast, the archive, the project page tab and a new chat in a project SHALL pass axe (serious and critical) in the light and dark themes.

#### Scenario: Chat organization works and is accessible
- **WHEN** the WebKit run moves, deletes and restores threads, searches, opens the archive and the project page, and starts a chat with ⌘N there, in each theme
- **THEN** every step works and axe reports no serious or critical violations
