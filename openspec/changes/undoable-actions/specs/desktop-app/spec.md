## ADDED Requirements

### Requirement: Done actions and undo in the app
The chat SHALL show the `action_done` events of a turn as one block: a line «✓ <summary>» per action with «Отменить» while it can be undone, «Отменить всё» for two or more, and «Отменено» after `action_undone`. «Отменить» SHALL call `POST /v1/undo/{id}` through the app; a refusal SHALL show as a toast with the human error.

#### Scenario: Done lines with undo
- **WHEN** a turn did three undoable actions and one without undo, and the user presses «Отменить» on the first and then «Отменить всё»
- **THEN** four lines are shown without a card, three `undo_action` calls are made and no «Отменить» is left

### Requirement: Undo toast outside the chat
An action done while another screen is open SHALL show a toast with «Отменить» for 10 seconds; an approved office edit SHALL offer «Отменить» in the chat like any done action.

#### Scenario: Office edit undone by a button
- **WHEN** an approved `office_edit` reported «Изменил документ budget.xlsx» with an undo id
- **THEN** the line offers «Отменить», which calls `undo_action` with that id

### Requirement: One approval card per model step
Approval requests sharing a `batch` id SHALL be shown as one card «Нужно ваше решение: n действий» listing what each call will do, with «Разрешить все (n)», «Разрешать в этом проекте» when the request carries `project` (otherwise «Разрешать в этом разговоре»), «По одному» (the usual cards) and «Отклонить все». A single card SHALL offer «Разрешать в этом проекте» instead of «в этом разговоре» when `project` is set. The Permissions screen SHALL list project grants with «Отозвать».

#### Scenario: Batched approval card
- **WHEN** two writes of one model step ask in a project thread and the user presses «Разрешать в этом проекте»
- **THEN** one card was shown, both calls are answered `allow_project`, and their cards read «Разрешено для этого проекта»

#### Scenario: Batched approval one by one
- **WHEN** the user picks «По одному» and denies the second call
- **THEN** two cards are shown and only that call is answered `deny`

#### Scenario: Project grants listed and revoked
- **WHEN** the Permissions screen lists a grant of `fs_write` in «Отчёт» and the user revokes it
- **THEN** `revoke_project_grant` is called and the row disappears
