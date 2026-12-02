# tasks-clarify Specification

## Purpose
Clarifying Inbox items into tasks (GTD): model suggestions with dates computed by code, ambiguity questions, the two-minute rule, split into parts, accepting, editing and rejecting cards, batch clarify and the agent tools.

## Requirements

### Requirement: Clarify suggestion from the model
For an Inbox item the daemon SHALL ask the clarify model (`modules.productivity.clarify_model`, else `default_model`) for one suggestion through a strict JSON schema without any date field (fields in design §1) and store the validated suggestion. The request SHALL carry the "now" line and the item text marked as data. An invalid answer SHALL give 502 `model_error` and store nothing.

#### Scenario: Action with context and due date
- **GIVEN** the item "позвонить Олегу насчёт договора до пятницы" captured on 2026-12-01 (Tuesday) in Europe/Moscow
- **WHEN** it is clarified and the model answers kind `action`, next action "Позвонить Олегу насчёт договора", context "@телефон", due phrase "до пятницы", energy `low`, estimate 10
- **THEN** the card has those values, the due date 2026-12-04 computed by code, and the model request had a response schema without any date field

#### Scenario: Invalid model answer
- **WHEN** the model answers text that is not JSON for the schema
- **THEN** the daemon answers 502 `model_error`, no suggestion is stored and the item stays in the Inbox

### Requirement: Due date computed by code
The due date of a suggestion SHALL come from `due_phrase` resolved by the temporal engine (rules, then the temporal fallback for uncovered spans) against the item's capture time; a phrase that does not occur in the item text SHALL be dropped with a warning on the card. An ambiguous phrase SHALL give candidates and a question instead of a value.

#### Scenario: Due anchored at the capture time
- **GIVEN** the item "сделать отчёт завтра" captured on 2026-12-01
- **WHEN** it is clarified on 2026-12-03 with due phrase "завтра"
- **THEN** the due date is 2026-12-02

#### Scenario: Invented phrase dropped
- **WHEN** the model gives the due phrase "в понедельник" for an item whose text has no such phrase
- **THEN** the card has no due date and a warning names the dropped phrase

#### Scenario: Uncovered phrase goes through the temporal fallback
- **GIVEN** an item whose time phrase the rules do not cover
- **WHEN** it is clarified
- **THEN** a second model call with the temporal expression schema extracts the phrase and the due date is the value the code computes from that expression

### Requirement: Ambiguity is asked once
A card whose due date is ambiguous SHALL NOT be accepted until a candidate is chosen. Accepting with a chosen candidate and `remember_rule` SHALL store the choice as a time rule in memory, so the same phrase resolves without a question afterwards. When the ambiguity has no rule to remember (e.g. a bare hour «в 7»), `remember_rule` SHALL NOT fail the accept: the item SHALL be accepted with the chosen candidate, no rule stored, and the response SHALL carry a warning that no rule was saved.

#### Scenario: Choose and remember
- **GIVEN** the item "позвонить маме в следующий четверг" captured on Monday 2026-11-30 with no stored rule
- **WHEN** the card (candidates 2026-12-03 and 2026-12-10) is accepted without a choice, then with due 2026-12-10 and `remember_rule`
- **THEN** the first accept gives 400 with the question, the second stores the action due 2026-12-10, and a later item "в следующий четверг" captured on a Monday is clarified with a single due date

#### Scenario: Remember on an ambiguity without a rule
- **GIVEN** the item "позвонить Олегу в 7" whose card has two candidate times and no rule options
- **WHEN** the card is accepted with one candidate as due and `remember_rule`
- **THEN** the action is stored with that due date, no rule is stored, and the response has the warning that no rule was saved

### Requirement: Two-minute rule
A suggestion of kind `action` estimated at two minutes or less SHALL be marked `two_minute`, and accepting it with `done` SHALL store the action as `done` with a completion time.

#### Scenario: Done at once
- **WHEN** the model estimates "ответить Ане да" at 2 minutes and the user accepts the card as done
- **THEN** the card was marked two-minute, the task item has status `done` and a completion time, and the Inbox item is `processed`

### Requirement: Accepting a card
Accepting a suggestion SHALL, in one transaction, create the task item its kind calls for (design §5), link it to its project (found by outcome, case-insensitive, or created) and to the Inbox item, set the Inbox item `processed` (`trashed` for trash), remove the suggestion, and then publish `inbox_changed`.

#### Scenario: Accept an action
- **WHEN** the card from "Action with context and due date" is accepted
- **THEN** `GET /v1/tasks?status=next` has the action with context "@телефон", due 2026-12-04, energy `low`, estimate 10 and the Inbox item id; the Inbox item is `processed`; an `inbox_changed` `updated` event was sent

#### Scenario: Project reused by outcome
- **WHEN** one item is accepted as kind `project` with outcome "Ремонт на кухне" and another as an action with project "ремонт на кухне"
- **THEN** there is one active project and both actions link to it

#### Scenario: Waiting, someday, reference and trash
- **WHEN** four cards of kinds `waiting` (Олег, due phrase "в пятницу"), `someday`, `reference` and `trash` are accepted
- **THEN** there are task items with statuses `waiting` (waiting on Олег, follow-up date), `someday` and `reference`, and the fourth Inbox item is `trashed` with no task item

### Requirement: Stale suggestions refused
A suggestion made for an earlier text of the item SHALL NOT be listed, and accepting it SHALL give 409 `conflict`.

#### Scenario: Stale suggestion refused
- **WHEN** an item's text is edited after its suggestion was made and the card is accepted
- **THEN** the daemon answers 409 `conflict` and nothing is stored

### Requirement: Edit and reject
Accept SHALL take optional edits of every field (an empty value clears it); an edited due date SHALL be an ISO date or datetime, or a phrase the temporal rules resolve against the current time, else 400. Edits that change the suggestion SHALL be stored as a correction example, and the most recent examples SHALL be included in later clarify requests. Reject SHALL remove the suggestion and keep the item in the Inbox.

#### Scenario: Edited before accept
- **WHEN** a card is accepted with context "@компьютер" and due "в понедельник" on Tuesday 2026-12-01
- **THEN** the action has context "@компьютер" and due 2026-12-07, a correction example is stored, and the next clarify request contains it

#### Scenario: Reject keeps the item
- **WHEN** a card is rejected
- **THEN** the item still has status `inbox`, `GET /v1/inbox/suggestions` no longer lists it, and no task item exists

### Requirement: Batch over the Inbox
`POST /v1/inbox/clarify` SHALL clarify Inbox items in capture order (given ids, or every item with status `inbox` and no fresh suggestion), one model call each, and return the cards and the per-item errors; one failed item SHALL NOT stop the batch. `POST /v1/inbox/accept` SHALL accept the stored suggestions of the given ids. `GET /v1/inbox/suggestions` SHALL list the fresh cards.

#### Scenario: Clarify the whole Inbox
- **GIVEN** three Inbox items and one processed item
- **WHEN** a client calls `POST /v1/inbox/clarify` and the model answers the second item with invalid JSON
- **THEN** there were three model calls, the response has two cards and one `model_error` for the second item, and `GET /v1/inbox/suggestions` lists two cards

#### Scenario: Accept a batch
- **WHEN** a client accepts the two cards with `POST /v1/inbox/accept`
- **THEN** both Inbox items are `processed` and two task items exist

### Requirement: Clarify follows the module
Clarify, accept, reject and the batches SHALL answer 409 `module_disabled` without any model call while the `productivity` module is off, and 409 `no_model` when no clarify or default model is set. Task items, projects and cards SHALL stay readable when the module is off.

#### Scenario: Module off
- **WHEN** the module is off and a client asks to clarify an item
- **THEN** the daemon answers 409 `module_disabled` and no model request is made

#### Scenario: No model
- **WHEN** the module is on, no default model is set, and a client asks to clarify an item
- **THEN** the daemon answers 409 `no_model`

### Requirement: Task storage
Task items and projects SHALL be stored in `lh.db` and survive a daemon restart; `GET /v1/tasks?status=` and `GET /v1/projects?status=` SHALL list them (oldest first; `all` for every status).

#### Scenario: Items survive a restart
- **WHEN** a card is accepted as a project and the daemon is restarted on the same data directory
- **THEN** `GET /v1/projects` and `GET /v1/tasks?status=next` return the project and its action

### Requirement: Agent clarify tools
The tools `inbox_list` (risk `read`), `inbox_clarify` (risk `read`) and `inbox_process` (risk `write`) SHALL belong to the `productivity` module. `inbox_process` SHALL accept a card with optional edits after the user approves the exact outcome shown in the approval.

#### Scenario: Tools hidden while off
- **WHEN** the productivity module is off and a turn starts
- **THEN** the model request lists none of `inbox_list`, `inbox_clarify`, `inbox_process`

#### Scenario: Process an item through the agent
- **GIVEN** the module is on and an item has a card
- **WHEN** the model calls `inbox_process` with the item id and context "@дом" and the user approves
- **THEN** the approval showed the next action and "@дом", and the task item exists with context "@дом"

### Requirement: Split suggestions
When an Inbox item holds several independent actions, clarify SHALL return one part per action, each with its own kind, next action, context, project, due phrase, energy, estimate and the verbatim fragment of the item it comes from; an item that is one thing SHALL keep a single part. A card SHALL show all parts; a single-part card SHALL serialize as before (no `parts` field).

#### Scenario: Two-part split
- **WHEN** the model answers two parts for «купить подарок маме до пятницы, позвонить Олегу насчёт договора после обеда»
- **THEN** the card has `parts` with both actions, the flat fields equal part 1, and there is no warning

#### Scenario: Single item unchanged
- **WHEN** the model answers one part (or the old single-object shape) for a one-action item
- **THEN** the card has no `parts` field, its flat fields hold the action, and `incomplete` is absent

### Requirement: Due date per part
Each part's due phrase SHALL occur in that part's fragment (in the item text when the fragment is not found verbatim) and SHALL be resolved by the temporal engine against the capture time; a phrase that does not occur SHALL be dropped with a warning naming the part.

#### Scenario: Part phrase not in its text dropped
- **WHEN** part 2 (fragment «позвонить Олегу насчёт договора после обеда») gives the due phrase «до пятницы»
- **THEN** part 2 has no due date and a warning names part 2 and the phrase, while part 1 keeps its due date

### Requirement: Nothing dropped silently
The prompt SHALL tell the model that every actionable fragment must appear in some part. Code SHALL check that every significant word of the item appears in some part; otherwise the card SHALL be marked `incomplete` with a warning quoting the uncovered words, and batch accept SHALL leave the item in the Inbox with a `conflict` error.

#### Scenario: Dropped task flagged
- **WHEN** the model answers only «Купить подарок маме» for the two-task item
- **THEN** the card is `incomplete`, a warning quotes «позвонить Олегу насчёт договора после обеда», and batch accept leaves the item in the Inbox

### Requirement: Accept all parts at once
Accepting a multi-part card (single accept, batch accept, the `inbox_process` tool) SHALL create every part and mark the Inbox item processed in one transaction; parts with kind `trash` SHALL create nothing, and the item SHALL be `trashed` only when every part is trash. The outcome SHALL list all created items and projects.

#### Scenario: Accept creates two tasks atomically
- **WHEN** a two-part card is accepted
- **THEN** two task items exist, both linked to the Inbox item, the Inbox item is `processed`, and the outcome lists both items
- **AND WHEN** the Inbox item is no longer in the Inbox at commit time
- **THEN** neither item is created

### Requirement: Edit or reject one part
An accept SHALL take per-part edits `parts: [{part, edit, done, remember_rule}]` (1-based; the top-level edit applies to part 1), and reject SHALL take an optional `part` that removes only that part from the stored card.

#### Scenario: Reject one part
- **WHEN** part 1 of a two-part card is rejected and the card is then accepted
- **THEN** only the remaining part is created and the Inbox item is processed

#### Scenario: Edit one part
- **WHEN** a two-part card is accepted with an edit of part 2's context
- **THEN** part 2 is created with the edited context and part 1 as suggested

#### Scenario: Scenario 9 end to end
- **WHEN** «купить подарок маме до пятницы, позвонить Олегу насчёт договора после обеда» is captured on Wednesday 2026-12-02, clarified and accepted in one action
- **THEN** «Купить подарок маме» `@город` is due 2026-12-04 and «Позвонить Олегу насчёт договора» `@телефон` is due 2026-12-02 14:00
