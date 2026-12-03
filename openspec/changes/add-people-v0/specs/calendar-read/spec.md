## ADDED Requirements

### Requirement: Attendees
Events SHALL carry attendees: iCalendar `ATTENDEE` (`CN`, `mailto:` address lowercased) and EventKit participants (name, `mailto:` URL, the current user left out); they SHALL be cached and returned by the API.

#### Scenario: Attendees
- **WHEN** an event has `ATTENDEE;CN=Анна Котова:mailto:Anna@Example.com`, `ATTENDEE:MAILTO:bob@example.com` and a room without email
- **THEN** the event has three attendees with names and lowercase emails where given
