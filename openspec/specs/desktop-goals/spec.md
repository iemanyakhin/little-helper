# desktop-goals Specification

## Purpose
Goals in the desktop app: the Goals screen and a goal page with progress, analysis and reflections.

## Requirements

### Requirement: Goals screen
The desktop app SHALL show «Цели» in the sidebar only while module `productivity` and its part `goals` are on, list goals as cards with title, level and target, a progress bar with percent, the schedule status («В графике», «Отстаёт», «Без срока», «Пауза»), the trend, the next action (or a warning when there is none) and the next reflection date, and open a goal page.

#### Scenario: Sidebar follows the module part
- **WHEN** part `goals` is off
- **THEN** the sidebar has no «Цели» item; when it is on, the item opens the goals list

#### Scenario: Goal cards with progress
- **WHEN** the daemon returns a goal at 57 % that is behind schedule
- **THEN** the card shows a 57 % progress bar marked as a warning and the status «Отстаёт»

### Requirement: Goal page
The goal page SHALL show the key results with progress, a check-in form, the next action, the analysis card («Разобрать цель», the proposal with warnings and «Принять» / «Отклонить»), the reflection history and «Провести рефлексию» with the framework's questions, and SHALL pass an accessibility check in the light and dark themes.

#### Scenario: Check-in from the goal page
- **WHEN** the user enters a new value for a key result and saves
- **THEN** the app posts the check-in and shows the progress from the daemon's answer

#### Scenario: Accept an analysis
- **WHEN** the user clicks «Разобрать цель» and then «Принять»
- **THEN** the app posts the accept and shows the new key results and next action
