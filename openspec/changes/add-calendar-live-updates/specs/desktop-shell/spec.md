## ADDED Requirements

### Requirement: Live Today calendar
Today's calendar block SHALL reload when the daemon announces `calendar_changed`, when the window gets focus and the last load is older than a minute, and on a small «Обновить» button in the block, which asks the daemon to re-read the calendars (`POST /v1/calendar/sync`) and then reloads; while it runs the button is disabled.

#### Scenario: Calendar refreshes on event, focus and button
- **WHEN** the daemon announces `calendar_changed`, or the window gets focus two minutes after the last load, or «Обновить» is pressed
- **THEN** Today shows the calendar as the daemon now reads it; a focus within a minute of the last load does not reload
