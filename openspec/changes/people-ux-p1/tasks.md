## 1. Daemon

- [x] 1.1 `PersonPrep` wire type; `People::prepare` (lists by code, `prep_schema`, `parse_prep`, privacy rule, notes)
- [x] 1.2 Route `POST /v1/people/{id}/prepare`
- [x] 1.3 Test `prepare_for_a_meeting` (`crates/lhd/tests/people.rs`)

## 2. App

- [x] 2.1 Tauri `person_prepare`
- [x] 2.2 People list: banner, capture box on demand, embedded in Memory
- [x] 2.3 Person page read-first; «…» → Изменить / Объединить с…; «+ Факт»; recording form on demand
- [x] 2.4 `PrepCard` (`pages/person-prep.tsx`)
- [x] 2.5 Tests: people-page.test (banner, edit mode, menu), ux-p1.test (`prepare_for_meeting`, `prepare_private_person`, `person_page_read_first`)
- [ ] 2.6 «Подготовиться» next to a meeting on Today (needs attendee → person on the calendar card)
- [ ] 2.7 Live check by the user after `lh service update`
