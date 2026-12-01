# memory-ui Specification

## Purpose
Lets the user see and control everything the assistant remembers, from the desktop app.

## Requirements

### Requirement: Memory screen
The desktop app SHALL have a "Память" screen listing current facts with text, kind, private and pinned badges, "valid since" date and a link to the source thread (or "добавлено вручную"), with text search and kind filter. Each fact SHALL offer edit, forget, pin/unpin, mark private/not private, show history and erase; erase SHALL ask for confirmation naming the fact.

#### Scenario: Edit from the screen
- **WHEN** the user edits a fact's text on the Memory screen
- **THEN** the list shows the new text and the fact's history shows the old one

#### Scenario: Source link
- **WHEN** the user clicks the source link of an extracted fact
- **THEN** the chat opens at the thread the fact came from

### Requirement: Review queue in the app
The Memory screen SHALL show pending candidates with their source and any proposed replacement, with Accept (text editable before accepting) and Reject; the sidebar SHALL show the number of pending candidates.

#### Scenario: Accept a replacement
- **WHEN** a candidate proposes replacing "Живёт в Москве" and the user accepts it
- **THEN** the new fact is current and the Moscow fact appears in its history

### Requirement: Memory usage in chat
An answer whose turn has a `memory_context` event SHALL show a collapsed line "Использованы факты (N)" that expands to the facts' texts with links to them on the Memory screen.

#### Scenario: Facts shown under an answer
- **WHEN** a turn used two facts
- **THEN** the answer shows "Использованы факты (2)" and expanding it lists both texts
