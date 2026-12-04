## ADDED Requirements

### Requirement: Moved service binary note
When `lh service install` or `lh service update` makes the service run a different program path than before, on macOS it SHALL print a note: macOS grants calendar and microphone access per binary path, the new path has none yet even if System Settings still shows lhd as allowed, and access is granted once with `lh calendar connect eventkit` and the first dictation. An update that keeps the path SHALL NOT print the note.

#### Scenario: Update names a moved service binary
- **GIVEN** a service definition that runs the build path
- **WHEN** the user runs `lh service update`, then runs it again
- **THEN** the first run reports the old path, and on macOS its output names the move and `lh calendar connect eventkit`; the second run reports no move and prints no note
