## MODIFIED Requirements

### Requirement: Sidebar
The sidebar SHALL list 13 px items: «Сегодня» and «Входящие» (with the Inbox count) only while the productivity module is on, «Чат» (with the threads waiting for a decision), «Проекты», «Цели» while the goals part is on, «Память» (with pending memory candidates; it also stands for the people screens), in Extended mode one item «Система», and «Настройки» pinned at the bottom. «Дела», the weekly review, «Люди» and the document search SHALL have no sidebar item: they open from Today, Memory and ⌘K, and their routes stay. ⌘1…⌘7 SHALL open Сегодня, Входящие, Чат, Проекты, Цели, Память and (Extended) Система. The thread list SHALL be in the chat screen («Разговоры»), not in the sidebar.

#### Scenario: Sidebar of prototypes v1
- **WHEN** the productivity module is on and the mode is Extended
- **THEN** the sidebar lists (in the order of prototypes v2) Сегодня, Входящие, Чат, Проекты, Цели, Память, Система and Настройки last; with the module off Сегодня and Входящие are neither in the sidebar nor in ⌘K

#### Scenario: Sidebar v2 in Simple mode
- **WHEN** the mode is Simple and `#/permissions` or `#/people` is opened
- **THEN** the sidebar has no «Система»; the permissions screen opens with its tabs, and «Память» is the current item for the people screen

## ADDED Requirements

### Requirement: Today leads to all tasks and the weekly review
Today SHALL link «Все дела →» to the actions screen and, while the weekly review part is on, show a card «Итоги недели» that opens the review.

#### Scenario: Today links
- **WHEN** Today opens with the productivity module and the review part on
- **THEN** «Все дела →» links to `#/actions` and the «Итоги недели» card is shown

### Requirement: One project picker per chat
The chat header chip SHALL be the only project picker of a chat: it lists workspace projects with their outcomes, then outcomes linked to no project; picking a workspace project for an existing thread moves the thread. The composer SHALL have no project picker. ⌘N (and «Новый чат» in ⌘K) in a chat that belongs to a workspace project SHALL start the new chat in that project.

#### Scenario: Composer has no project picker
- **WHEN** a new chat opens
- **THEN** the composer bar has no project button and the header chip reads «Проект разговора: Без проекта»

#### Scenario: New chat inherits the project
- **WHEN** a chat of the project «Отчёт» is open and the user presses ⌘N
- **THEN** the route is the new chat in «Отчёт»
