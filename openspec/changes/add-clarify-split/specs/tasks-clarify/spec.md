## ADDED Requirements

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
