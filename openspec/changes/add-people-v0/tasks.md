## 0. Spike

- [x] 0.1 Copy of the backup export (read-only source) into Relate and SQLite, migrate names, alias round trip; results in design §1 (`crates/lh-memory-relate/tests/people_spike.rs`)

## 1. Memory model and engines

- [x] 1.1 `lh_memory::people`: `Entity`, `Interaction`, `fold_name`, case-form tier, `Directory` (roots, groups, resolve, fact links), `merge`, `split`, `contact`, `migrate_names`; unit tests `alias_resolution`, `merge_and_split_keep_provenance`, `last_contact_is_computed_by_code`, `migration_types_names`, `name_forms`, `interaction_validation`
- [x] 1.2 `MemoryGraph` people methods; SQLite tables; Relate `:Node`, `:Interaction`, `MERGED_INTO`, `WITH`
- [x] 1.3 Contract tests on both engines: `people_entities_round_trip`, `people_aliases_resolve`, `people_merge_split_survive_reopen`, `people_interactions` («Same people behavior on both engines»)
- [x] 1.4 Backup: `export_people`/`parse_people`, `nodes.jsonl`, `interactions.jsonl`, format 2, restore; test `people_export_leaves_private_out`

## 2. Calendar attendees

- [x] 2.1 `lh-platform` `EkAttendee` + `mailto` (EventKit participants, current user excluded); test `mailto_addresses`
- [x] 2.2 `lh-calendar` `Attendee`, iCalendar `ATTENDEE`; test `attendees_with_names_and_emails` («Attendees»)
- [x] 2.3 Cache column `calendar_events.attendees`, API `CalendarEvent.attendees`

## 3. Daemon

- [x] 3.1 Migration 0015 (`task_items.waiting_person_id`, `people_proposals`, `calendar_events.attendees`); store `people.rs`
- [x] 3.2 `lhd::people`: snapshot, summaries and pages computed by code, create/patch/aliases/merge/split/note, interactions, resolve, capture (model + code), proposals accept/reject, migration at start, privacy for models
- [x] 3.3 `people_api.rs` + SSE `people_changed`, feature `people`
- [x] 3.4 Waiting resolver on save; `TaskPatch.waiting_person_id`
- [x] 3.5 Tools `people_search`, `person_show`, `interaction_add`
- [x] 3.6 Composer group «Люди», context kind `person`
- [x] 3.7 Brief «Ждём от людей»; weekly review names linked persons
- [x] 3.8 Tests (`crates/lhd/tests/people.rs`): `alias_resolution`, `merge_and_split_keep_provenance`, `last_contact_with_fixed_clock`, `calendar_attendees_count`, `waiting_resolves_to_person`, `brief_names_people_with_waiting_items`, `capture_review_flow_with_mock_model`, `privacy_for_cloud_models`, `interaction_add_needs_approval`, `composer_person_refs`, `relate_engine_round_trip`

## 4. CLI

- [x] 4.1 `lh people list|show|add|alias|merge|split|note|log|capture|proposals|accept|reject`; tests `people_cli_round_trip`, `russian_day_forms`

## 5. Desktop

- [x] 5.1 Tauri commands (14) + `people-changed` event; Rust test `tests/people.rs`
- [x] 5.2 «Люди» list, person page, capture review; sidebar in both modes, ⌘K; Vitest «People screen» scenarios; e2e `people.spec.ts` with axe in both themes

## 6. Checks and live check

- [x] 6.1 fmt, clippy -D warnings, `cargo test --workspace`, `openspec validate --all --strict`, UI lint/tsc/vitest/playwright
- [x] 6.2 Live check (user, after `lh service update`): `lh people list` shows migrated names (expected: topic «образование» with `--kind all`); `lh people add "Иван Петров" --alias Ваня --email <real attendee email>`; `lh people capture "вчера встретил Ваню, он ищет дизайнера"` → `lh people accept <id>`; `lh people show Ваня` prints «последний контакт 1 день назад»; calendar attendees appear after the next calendar refresh; «Люди» in the app
  - Result (2026-12-03, user, checklist §5): person accepted from chat, `lh people show Иван` shows last contact and the fact, «Люди» screen, calendar attendee by email counted as contact.
