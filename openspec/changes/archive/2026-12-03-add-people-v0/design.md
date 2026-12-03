## Context

Source: research «Little Helper: граф заметок и личная CRM» (3 Dec 2026), recommendation and §6.8 P0. Facts already have entities (`entities: Vec<String>`, lowercase names), bitemporal history, sources, `private`; the memory graph has two engines behind `MemoryGraph` with one contract suite (ADR 0002). Waiting items have `waiting_on` as free text. The calendar had no attendees.

## 1. Spike (Step 0, 3 Dec 2026)

Done on a copy of the user's backup export (`backup/facts.jsonl`, `entities.jsonl` copied read-only from the data directory to `/tmp/lh-people-spike/export`; the data directory was not written). Test: `crates/lh-memory-relate/tests/people_spike.rs` (ignored; `LH_PEOPLE_SPIKE_EXPORT=<copy>`), which imports the facts into fresh Relate and SQLite stores, runs the migration, checks idempotence and an alias round trip, and resolves every migrated name in upper case.

Result:
- The export holds 6 facts (5 current) and 1 entity name, `образование` (a `fact`-kind fact). Migration on both engines: one `topic` «образование», not private, 1 current fact linked by name; a second run creates nothing; alias add + resolve works on both engines.
- No person exists yet, so the migration cannot hurt real people data; the schema choice is driven by the contract tests, not by data volume.
- Relate 1.4 stores list properties (`aliases`, `emails`, `people`) and returns them as lists; `MERGE (n:Node {name})` + `SET` gives upsert; `UNWIND … MATCH … MERGE` makes `WITH` edges. All six new contract tests pass on both engines with the same expectations.
- Snowball Russian stems are unusable for names («Иван» → `ива`, «Ивану» → `иван`, «Сергей»/«Сергея» → `серг`/`серге`), so the second resolution tier strips a fixed list of case endings instead (§2).

Decision from the spike: **records in the engines, logic in shared code.** Engines get six CRUD methods (`put_entities`, `entities`, `delete_entities`, `put_interactions`, `interactions`, `delete_interactions`); resolution, merge groups, fact links and contact computations live once in `lh_memory::people`, so both engines behave the same by construction and the contract suite only checks storage.

## 2. Identity

- `Entity {id, kind, name, aliases, emails, private, created_at, updated_at, merged_into, merged_at}`; ids UUID v7.
- `fold_name`: lowercase, `ё`→`е`, NFD minus combining marks (`й` kept), `. , - – — _` and runs of spaces become one space.
- Resolution tiers: (1) exact — an id (any id in a merge group resolves to its root), an email, or a folded name/alias; (2) case forms — same number of words and each pair shares a base form after stripping one ending from a fixed list (`а я у ю е и ы ь ом ем ой ей ою ею ым им ах ях ами ями ого его ому ему ыми ими`, ≥ 3 letters left, also `base+й`). Diminutives are never guessed: «Ваня» is an explicit alias. Two or more roots → `Ambiguous` (HTTP 409 `ambiguous` with candidates), never a silent pick.
- Where nobody confirms (waiting items on save), only tier 1 is used. Lookups by the user (CLI, API path, capture proposal, tool) use both.
- **Merge** writes only `source.merged_into = target` (+ time); names, emails, facts and interactions stay where they were, reads follow `merged_into` to the root (cycle-safe). The person is private if any member is. **Split** clears `merged_into`; everything returns because nothing was moved. Relate also keeps a `MERGED_INTO` edge.
- **Facts** link by entity strings: new facts about an entity get `[<id>, <folded name>]` (the id survives renames, merges and splits; the name keeps search and the Memory screen readable). Older facts link by a name that resolves exactly to one root.

## 3. Storage

- SQLite: `entity_nodes` (aliases and emails as JSON text), `interactions` (+ `source` JSON), `interaction_people (interaction_id, entity_id, pos)`.
- Relate: `(:Node {name: id, kind, title, aliases[], emails[], private, …})`, `(:Node)-[:MERGED_INTO]->(:Node)`, `(:Interaction {name: id, …, people[]})-[:WITH]->(:Node)`. `:Entity` (fact names) is unchanged.
- Capture proposals live in `lh.db` (`people_proposals`, JSON body) like memory candidates: they are not memory until accepted. Migration 0015 also adds `task_items.waiting_person_id` and `calendar_events.attendees` (JSON).

## 4. Computed by code

`today` is the user's date (lh-time zone). Last contact = max date ≤ today over the person's interactions and calendar meetings (from the cache only, [today−365 d, today+30 d], productivity module on) where an attendee's email is one of the group's emails or the attendee name resolves exactly to the root; a meeting already recorded as an interaction with `calendar` source is not counted twice. `days_since_contact = today − last` (civil days). Contact count = those contacts. Upcoming = meetings from today on. Open waiting = waiting items whose `waiting_person_id` is in the group, or whose `waiting_on` resolves exactly to the root.

Calendar attendees: EventKit `EKCalendarItem.attendees` → `EKParticipant.name`, `URL` (`mailto:` only), `isCurrentUser` excluded; iCalendar `ATTENDEE` value (`mailto:`) and `CN`. Both are available without new permissions (full access is already required). Attendees of cached events appear after the next fetch.

## 5. Migration

At daemon start (idempotent): every fact entity string that is not an entity id and resolves to nothing becomes an entity — `person` (private) when a `person`-kind fact uses it, else `topic`. Merging duplicates is left to the user (`lh people merge`).

## 6. Privacy

- New persons and every fact created through people (notes, capture) are private; interactions are private while any of their people is (recomputed when a person's flag changes or after a merge).
- Cloud models: `people_search` omits private people (`private_hidden` count), `person_show` and `@person` refuse a private person, and for a non-private person drop private facts and interactions. Local models see everything. The memory block already excludes private facts.
- MCP: no people tools in v0; person facts are private, so the existing «No private facts over MCP» rule covers them.
- Backup: private entities and interactions (and interactions naming a left-out entity) are excluded unless `backup.include_private`.
- Capture sends the user's own phrase (nothing from the store) to the capture model: `memory.extract_model`, else `default_model`. A user who wants captures to stay local sets a local extraction model.

## 7. Decisions

- «Люди» is core memory, not a module: visible in Simple and Extended sidebars; only calendar and waiting data depend on the productivity module (they come from it).
- A person note is a fact (kind `person`), not an interaction: it must not move the last contact.
- Interaction dates are civil dates (no time): «N дней назад» needs no more and avoids zone bugs.
- Brief: section «Ждём от людей» (name — open count). Weekly review: waiting entries show the linked person's canonical name.
- API path `/v1/people/{ref}` accepts an id, name, alias or email; static sub-paths (`resolve`, `changes`, `capture`, `proposals`, `interactions`) take precedence.

## Risks

- Wrong matches of namesakes: mitigated by «ask on ambiguity», exact-only automatic linking, reversible merge.
- The case-ending tier can match two different short names that share a base (e.g. «Ян»/«Яна» stays exact-only because bases need ≥ 3 letters); the user confirms such matches.
