## Why

UX research task 5 «Подготовиться к встрече» (P1-6): on «Сегодня» the meeting is visible but has no action; the brief exists only on the person page (people-ux-p1 task 2.6 left open).

## What Changes

- `GET /v1/people/meetings[?date=YYYY-MM-DD]`: the day's meetings (default today) with the known persons among their attendees, matched by code exactly as the person page does (an email of the person, or a name that resolves to that person alone). Persons only; cancelled meetings left out.
- «Сегодня»: a meeting that has not ended and has known persons shows «Подготовиться» (one button per person when there are several); it opens the same brief card as the person page («Подготовиться к встрече»). The list reloads with the calendar and on `people-changed`; an older service gives no buttons.

## Capabilities

### Modified Capabilities
- `people`: the day's meetings with known persons.
- `desktop-shell`: «Подготовиться» on Today.

## Impact

`lh-proto` (`DayMeetings`, `MeetingPeople`), `lhd` (`People::meetings_of_day`, route), desktop (`people_meetings` command, `useMeetingPeople`, `CalendarSection` `people`/`onPrepare`, Today page).
