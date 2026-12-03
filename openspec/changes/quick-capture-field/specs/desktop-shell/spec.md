## ADDED Requirements

### Requirement: Quick capture in the app
The Inbox screen SHALL have a field «Записать мысль…» whose Enter stores the text in the Inbox without a model; ⌘K SHALL offer «Записать: «<query>»» for a query of two or more characters. After a capture a toast «Записано во «Входящие»» SHALL offer «Открыть» (the Inbox) and «Отменить», which deletes the new item.

#### Scenario: Capture from the Inbox field
- **WHEN** the user types «позвонить маме в субботу» in «Записать мысль…» and presses Enter, then «Отменить» in the toast
- **THEN** `inbox_capture` got the text, the field is empty, the list shows the item, and `inbox_delete` removed it

#### Scenario: Capture from ⌘K
- **WHEN** the user types «купить хлеб» in ⌘K and picks «Записать: «купить хлеб»»
- **THEN** the text is captured and the toast offers «Отменить»
