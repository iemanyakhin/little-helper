## ADDED Requirements

### Requirement: The day's meetings with known people
`GET /v1/people/meetings` SHALL return, for `date` (default today; not `YYYY-MM-DD` is 400), the calendar meetings of that day that are not cancelled and have at least one known person among the attendees, in start order, each with its event ids, title, start and the persons (root entities, kind person). An attendee SHALL match a person by one of the person's emails or by a name that resolves exactly to that person alone.

#### Scenario: Today's meetings name the known people
- **GIVEN** today's meetings with a known email, with a known name, with an unknown email, a cancelled one, one with an organization's name, and a meeting tomorrow
- **WHEN** the meetings of today and of tomorrow are read, and a date phrase is passed
- **THEN** today lists the first two with their persons, tomorrow lists one, and the phrase is 400
