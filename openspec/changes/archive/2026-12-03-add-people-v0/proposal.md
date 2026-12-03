## Why

Research «граф заметок и личная CRM» (3 Dec 2026, private research repo) recommends building a «Люди» layer in small slices: personal CRMs die of manual entry, and Little Helper already has most inputs (facts with sources, waiting items, calendar, capture, Telegram). Today an entity is only a lowercase name on a fact: two Ivans merge into one, «Ваня» and «Иван Петров» are different things, nothing records a meeting, and «when did I last talk to …» has no answer. This change is step P0 of that plan («Люди v0»).

## What Changes

- **Typed entities** in the memory graph (both engines): `person | org | topic`, stable UUID v7 id, canonical name, explicit aliases (case, `ё`, diacritics and spacing are folded; Russian case forms match on a second tier; diminutives are never guessed), emails, `private` (new persons private), reversible merge (`merged_into`, nothing rewritten, provenance kept) and split.
- **Interactions**: `meeting | conversation | message` on a calendar date computed by code (lh-time), with people (entity ids), note, source (`manual`, `calendar` event id, `telegram`, `chat` thread+seq), private flag.
- **Computed by code**: last contact (latest past interaction or calendar meeting where an attendee is the person by email or exact name), contact count, open waiting items, upcoming meetings (30 days).
- **Calendar attendees**: EventKit `EKParticipant` (name, `mailto:` URL, the user excluded) and iCalendar `ATTENDEE` (`CN`, `mailto:`) are read, cached and returned by the calendar API.
- **Capture by phrase** «встретил Ивана, он ищет дизайнера»: the capture model proposes people + interaction + facts; code computes the date and resolves names; the proposal waits in a review queue; accept (choosing among namesakes, creating new private persons) or reject.
- **Waiting items** get `waiting_person_id`, resolved from `waiting_on` by exact name when saved (the string stays); `PATCH` can link by hand.
- **Migration**: fact entity names not covered by an entity become typed entities at daemon start (a name of a `person` fact → private person, else topic); idempotent.
- **API** `/v1/people*` (feature `people`), SSE `people_changed`; **tools** `people_search`, `person_show` (read; private people and facts only for local models), `interaction_add` (write, approval); **composer** `@` group «Люди», context kind `person`; **brief** section «Ждём от людей», weekly review names linked persons (productivity module on).
- **Backup**: `nodes.jsonl` and `interactions.jsonl` (format 2), private entities and interactions only with `backup.include_private`; restore reads them.
- **CLI** `lh people list|show|add|alias|merge|split|note|log|capture|proposals|accept|reject`.
- **Desktop** screen «Люди» (list, person page, capture review), visible in Simple and Extended modes.

Out of scope (v1+): keep-in-touch cadence and reminders, meeting briefs, notes graph/backlinks, Apple Contacts import, erase/export of one person, people over MCP, Telegram forward capture; enrichment from the web — never.

## Capabilities

### New Capabilities
- `people`: entities, aliases, merge/split, interactions, computed contact data, capture review, privacy, API, tools.
- `cli-people`: `lh people …`.
- `desktop-people`: the «Люди» screen.

### Modified Capabilities
- `memory-graph-store`: typed entity and interaction records in the storage contract.
- `git-backup`: people files in the export and restore.
- `tasks-lists`: waiting items linked to a person.
- `calendar-read`: attendees.
- `composer-context`: `@` persons.
- `daily-brief`: people with open waiting items.

## Impact

`lh-memory` (`people` module, trait methods, SQLite tables, contract suite, `export_people`), `lh-memory-relate` (`:Node`, `:Interaction`, `MERGED_INTO`, `WITH`), `lh-platform` (`EkAttendee`, `mailto`), `lh-calendar` (`Attendee`), `lh-proto` (`people`, `TaskItem.waiting_person_id`, `TaskPatch.waiting_person_id`, `CalendarEvent.attendees`, `BriefData.waiting_people`, compat `people`, context kind `person`), `lhd` (`people`, `people_api`, `tools::people`, migration 0015, store/people, backup, brief, review, composer, tasks), `lh-cli` (`people`), desktop app.
