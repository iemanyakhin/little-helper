## 1. Remember dedupe

- [x] 1.1 `memory_remember` checks `extract::duplicate_of` (scope + user scope) before storing; returns `already_remembered` with the fact id; lhd test `remembering_the_same_fact_twice_stores_it_once` («Remembering the same fact twice stores it once»)
- [x] 1.2 `similarity::is_duplicate` respects negation; unit test `negation_is_not_a_duplicate`

## 2. People lookup

- [x] 2.1 `Directory::resolve` third tier `name_contains`; unit tests `first_name_resolves_to_the_only_person_with_it` («First name resolves to the only person with it»), `shared_first_name_is_ambiguous` («A first name shared by several persons is ambiguous»); lhd test `first_name_resolves_over_the_api`
- [x] 2.2 `lh people show` prints the candidates of an ambiguous name; unit test `ambiguous_name_lists_the_candidates` («Ambiguous name lists the candidates»)

## 3. Facts about other people

- [x] 3.1 `Directory::persons_named`, `persons_of`, `without_names`; unit test `persons_named_in_text`
- [x] 3.2 `memory_remember` routes to the person (private, user scope, linked); lhd test `remembered_fact_about_a_person_goes_to_the_person` («Remembered fact about a person goes to the person»)
- [x] 3.3 Guard in `Memory::add`/`supersede`; lhd test `project_memory_never_stores_a_public_fact_about_a_person` («Project memory never stores a public fact about a person»)
- [x] 3.4 Extraction `route_people`; unit tests `extracted_fact_about_a_person_becomes_a_private_person_fact`, `extracted_person_fact_already_on_the_person_is_dropped`; lhd test `extracted_fact_about_a_person_is_private` («Extracted fact about a person becomes a private person fact», «Extracted person fact the person page already has is dropped»)
- [x] 3.5 `POST /v1/memory/privatize-people`, `lh memory privatize-people [--apply]`; lhd test `cleanup_marks_old_person_facts_in_project_memory_private` («Cleanup marks old person facts in project memory private»)

## 4. Meetings and the people screens

- [x] 4.1 CLI person view explains meeting matching; unit test `person_page_explains_how_meetings_are_matched` («Person page explains how meetings are matched»)
- [x] 4.2 Attendee without email matches by name; lhd test `attendee_without_email_matches_by_name` («Attendee without email matches by name»)
- [x] 4.3 Desktop: persons by default, no «контактов не было» for organizations/topics, meeting hint, «Это дубль»; UI tests in `people-page.test.tsx` («People list shows persons by default», «Person page explains how meetings are matched», «Duplicate fact is forgotten from the person page»)

## 5. EventKit without unsafe

- [x] 5.1 `calendar::eventkit_jxa` (JXA helper, JSON parsing); unit test `eventkit_read_through_the_helper_keeps_every_field` («EventKit read through the helper keeps every field»); macOS tests `helper_answers_status`, `helper_reads_event_fields`
- [x] 5.2 Long-lived `watch` helper with its own run loop, restart; `run_with_main_run_loop` runs the daemon directly; existing `sigterm_shuts_down_gracefully`
- [x] 5.3 `objc2*`/`block2` removed, workspace lints and `#![forbid(unsafe_code)]` in `lh-platform` («No unsafe code in the workspace»: `cargo build` fails on any `unsafe`); ADR 0008

## 6. User steps (live, need the real service; agents do not run them)

- [x] 6.1 `lh service update`, then `lh calendar watch --test` and edit an event in Calendar.app: a notification arrives (the helper inherits lhd's calendar permission); System Settings → Privacy → Calendars shows no separate «osascript» entry
  - Result (2026-12-03, user, checklist §3): `lh calendar watch --test` + event moved → Today updated within seconds.
- [x] 6.2 `lh calendar today` shows the same events with attendees as before
  - Result (2026-12-03, user, checklist §3, §5): Today shows meetings; meeting with attendee ivan@test123.com matched to the person.
- [x] 6.3 On the Air: `lh memory privatize-people` (dry run) — check the list (expected: «Иван Петров — ищет дизайнера; телефон: …»), then `lh memory privatize-people --apply`; the project's `.lh/memory/` no longer has it after the next export (older commits of that project still do)
  - Result (2026-12-03, user, checklist §1, §5, assistant on the Air after PR #6): `lh people show Иван` → «Иван Петров 🔒», both facts private.
- [ ] 6.4 On the Air: «Это дубль» on the duplicate fact of «Иван Петров»; `lh people show Иван` opens the person

Open after archive (2026-12-03, see docs/acceptance/checklist-2026-12-03.md «Открыто после архивации»): 6.1 System Settings → Privacy → Calendars without a separate «osascript» entry not checked; 6.3 the project's `.lh/memory/` export after privatizing not checked; 6.4 the old duplicate fact is still there (`lh memory forget 01a23ad4-219f-76db-a184-e59e2a00729e`); the confirmation card on a duplicate → P1.
