## Why

UX research H11, H12 (backlog P1-6, prototype `person.html`): the person page opened with input forms, capture proposals took the top of the list, and nothing helped before a meeting.

## What Changes

- People list (the «Люди» tab of Memory): capture proposals wait behind one banner «Предложено записать: n …» with «Разобрать»; «Записать встречу или разговор» opens the capture box on demand.
- Person page reads first: header with «Подготовиться к встрече» (persons), «Записать встречу или разговор» and «…» (Изменить, Объединить с…). Names, emails, privacy, split and deleting records appear only in the edit mode; a fact is added by «+ Факт».
- «Подготовиться к встрече»: new daemon endpoint `POST /v1/people/{ref}/prepare`. Code picks the next calendar meeting (30 days), current facts (10), open waiting items and the last three interactions; the chat model only writes a 2–3 sentence summary and topics. A private person is not sent to a cloud model (the brief then has the lists and a note); a missing or failing model also leaves the lists.

## Capabilities

### Modified Capabilities
- `people`: the prepare endpoint.
- `desktop-people`: banner, read-first page, the meeting brief.

## Impact

`crates/lh-proto/src/people.rs` (`PersonPrep`), `crates/lhd/src/{people,people_api}.rs`, test `crates/lhd/tests/people.rs::prepare_for_a_meeting`, Tauri `person_prepare`, `apps/desktop/ui/src/pages/{people-page,person-page,person-prep}.tsx`.
