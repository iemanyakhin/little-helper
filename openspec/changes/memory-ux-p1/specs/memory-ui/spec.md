## MODIFIED Requirements

### Requirement: Memory screen
The desktop app SHALL have a "Память" screen with the tabs «Факты», «Люди» (the people list) and «Предложено запомнить (n)». «Факты» lists current facts with text, kind, private and pinned badges, "valid since" date and a link to the source thread (or "добавлено вручную"), with text search and kind filter. Each fact SHALL show one button «Исправить» and a menu «…» with pin/unpin, «Только для моделей на этом Mac» (or back), history, «Больше не учитывать» and «Удалить навсегда…»; the last SHALL ask for confirmation naming the fact.

#### Scenario: Edit from the screen
- **WHEN** the user edits a fact's text on the Memory screen
- **THEN** the list shows the new text and the fact's history shows the old one

#### Scenario: Source link
- **WHEN** the user clicks the source link of an extracted fact
- **THEN** the chat opens at the thread the fact came from

#### Scenario: One button and a menu
- **WHEN** a fact is shown
- **THEN** its only buttons are «Исправить» and «…», and «Удалить навсегда…» from the menu asks «Удалить факт навсегда?» before erasing

#### Scenario: Memory tabs
- **WHEN** Memory opens and the user picks «Люди», then «Предложено запомнить»
- **THEN** the tabs are «Факты · Люди · Предложено запомнить (0)», the routes are `#/people` and `#/memory/proposed`, and the people list is shown
