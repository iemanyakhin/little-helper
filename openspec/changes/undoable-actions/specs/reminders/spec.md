## MODIFIED Requirements

### Requirement: Reminder tool
The tool `reminder_add {text, when}` SHALL be offered whether or not the module is on, describe the reminder and the moment computed by code (and a note when it falls inside the quiet hours), refuse past moments, create the reminder without an approval card and report «Напомню …» with undo, which cancels the reminder if it has not gone out.

#### Scenario: Reminder tool shows the computed moment
- **WHEN** the tool is prepared with «позвонить Олегу», «завтра в 10» on 2026-12-01
- **THEN** the description says «Напомнить: позвонить Олегу» and «Когда: 2 декабря 10:00 («завтра в 10»)», a 23:00 time adds the quiet-hours note, «вчера» fails, and the call creates the reminder
