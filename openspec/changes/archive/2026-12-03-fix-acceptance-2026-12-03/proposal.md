## Why

The acceptance walk of 2026-12-03 on the MacBook Air (`docs/acceptance/checklist-2026-12-03.md`) found:

1. «запомни: я пишу отчёты по ГОСТ» said twice stored two identical current facts: `memory_remember` adds without a duplicate check (only extracted candidates are checked).
2. `lh people show Иван` answered `not_found` for «Иван Петров»: lookup took only ids, emails, exact names and case forms with the same number of words.
3. Privacy bug: a people capture «встретил Ивана Петрова, он ищет дизайнера» in a thread linked to a project also produced a non-private fact «Иван Петров — ищет дизайнера; телефон: …» in scope `project:<id>`; project facts are written to the project's `.lh/memory/`, which is in git.
4. The person had no email and the calendar event no attendees (data, not code), but nothing on the person page explains how meetings are matched.
5. The user decided to remove `unsafe` from our code: EventKit went through `objc2-event-kit` with `unsafe` in one file (deviation from ADR 0001).
6. The «Люди» screen with «Кто: Все» listed topics («казань», «образование») with «контактов не было» next to persons; the extracted duplicate fact showed on the person page with no way to drop it.

## What Changes

- **memory-facts**: `memory_remember` does not store a fact that is a duplicate (same similarity as extraction; a negated statement is never a duplicate of the plain one) of a current fact in the same scope or the user scope; it answers `already_remembered` with the fact id and «уже помню: …». A fact about other people (it names a known person or has kind `person`) is stored as a private `person` fact in the user scope, linked to the person when one is named; the approval card says so. Whatever path writes a fact outside the user scope, a fact about other people there is stored private. `POST /v1/memory/privatize-people` (dry run unless `apply`) finds non-private facts about other people outside the user scope and marks them private.
- **memory-review**: extracted candidates about other people become private `person` candidates linked to the person, and are dropped when the person's facts already say it (names left out of the comparison). The extraction prompt says so.
- **people**: `resolve` gets a third tier: names that contain every word of the query as a word, a case form or a prefix of three letters or more («Иван» → «Иван Петров» when unique; several → `many`/`ambiguous` with candidates). Calendar attendees without email match by display name (exact name or alias), as before; now covered by a scenario.
- **cli-people**: `lh people show` lists the candidates of an ambiguous name; the person view explains how calendar meetings are matched and how to add an email (`lh people alias "Иван Петров" --email …`).
- **cli-memory**: `lh memory privatize-people [--apply]`.
- **desktop-people**: the list shows persons by default (organizations, topics and «Все» behind the «Кто» filter); rows of organizations and topics never contacted show no «контактов не было»; the person page explains meeting matching and offers «Это дубль» on each fact (forgets it; history kept).
- **calendar-read**: EventKit runs in a helper process (`osascript` JXA) with no `unsafe` code in the workspace; change notifications come from a long-lived helper with its own run loop; `lh-platform` forbids `unsafe` again (ADR 0008). `lhd` no longer serves the main run loop.

## Capabilities

### Modified Capabilities
- `memory-facts`, `memory-review`, `people`, `cli-people`, `cli-memory`, `desktop-people`, `calendar-read`

## Impact

`lh-memory` (`people::Directory::resolve`/`persons_named`/`persons_of`/`without_names`, `extract::third_person`/`duplicate_of`/`route_people`, `similarity::is_duplicate` negation), `lhd` (`tools::memory` remember plan and dedupe, `memory` guard + `privatize_people` + extraction routing, `memory_api`), `lh-proto` (`PrivatizePeople`, `PeopleFactsPrivatized`, additive), `lh-cli` (`people show`, `memory privatize-people`), `lh-core` (approval strings), `lh-platform` (`calendar::eventkit_jxa`, no `objc2`), desktop UI (people list filter, person page hint and «Это дубль»), ADR 0008.
