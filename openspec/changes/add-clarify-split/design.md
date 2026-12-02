## Context

`add-tasks-clarify` stores one suggestion per Inbox item: a flat `ClarifyFields` plus metadata. The model answers one strict JSON object. Scenario 9 needs one item to become several next actions, each with its own context and due date, accepted at once.

## Decisions

### Parts inside one suggestion, not several Inbox items
Capture stays model-free (Telegram, hotkey). Splitting is a clarify decision, so the parts live in the item's one stored suggestion (JSON blob in `clarify_suggestions`, no migration). Accept turns all parts into task items and marks the one Inbox item processed in the same transaction as before.

### Wire shape: part 1 flat, `parts` only for two or more
`ClarifySuggestion` keeps the flattened fields, `two_minute`, `project_id`, `reason`, `rule_options` of part 1. `parts: Vec<ClarifyPart>` is set only when there are at least two parts and then holds all of them, part 1 included. `incomplete: bool` is skipped when false. A single-part card serializes exactly as before, so the desktop UI branch and older clients keep working; an older client sees part 1 of a split card (documented limitation until the UI shows parts).

Each `ClarifyPart` has `text` (the fragment), the flat fields, `two_minute`, `project_id`, `reason`, `rule_options`. Warnings stay in the suggestion's `warnings`, prefixed with `part N:` when there are several parts.

### Model schema
Strict schema `{"parts": [part]}` with `additionalProperties: false`; each part has `text` and the old fields (all required, optional ones nullable, no date field). At most 10 parts are kept. An answer with `kind` at the top level (old shape, lenient providers) is read as one part. An empty `parts` array is a model error.

### Due phrase per part
The phrase must occur in the part's own `text` when that fragment occurs verbatim in the item, else in the item text (a model that paraphrases the fragment still gets the old rule). So «до пятницы» attached to the Oleg part, whose fragment is «позвонить Олегу насчёт договора после обеда», is dropped with a warning. Resolution is unchanged (`TimeCtx::resolve_text_at`, anchored at the capture time).

### Coverage check by code
The prompt tells the model never to drop content. Code checks it: every word of the item (letters/digits, three or more characters, minus a short list of connectors such as «и», «также», «and», «then») must appear in some part's `text`, `next_action`, `project`, `waiting_on` or `due_phrase`. Comparison is lowercase with ё = е and a 4-character stem prefix for inflection («Олегу» ≈ «Олег»). Uncovered words → warning `text in no part: «…»` and `incomplete: true`. The check runs when the answer carries fragments (the strict schema requires them); an answer in the earlier single-object shape has none and is not checked. Batch accept refuses incomplete cards with `conflict` (the item stays in the Inbox for the user); a single accept, which the user triggers on the card they see, still works.

### Edit and reject one part
- `AcceptRequest.parts: [PartEdit {part, edit, done, remember_rule}]`, `part` 1-based. Top-level `edit`, `done`, `remember_rule` apply to part 1 (unchanged meaning for single-part cards). Giving both top-level edits and a `parts` entry for part 1, an unknown part number or a duplicate is `invalid_request`.
- Kind `trash` on a part creates nothing for that part. The Inbox item becomes `trashed` only when every part is trash, else `processed`.
- `POST /v1/inbox/{id}/reject` takes an optional body `{"part": N}`: part N is removed from the stored card and the rest is kept (renumbered); removing the last part deletes the card. Without a body it rejects the whole card, as before. A part reject does not change coverage warnings (the user chose to drop it).
- CLI: `lh inbox accept <id> --part N [edit flags]` applies the flags to part N; `lh inbox reject <id> --part N`. Interactive `lh inbox clarify` prints every part and `a` accepts all; `e` asks which part to edit.
- Tool `inbox_process`: top-level edits = part 1; optional `parts: [{part, …edits, done}]`. The approval text lists every part.

### Accept transaction
`AcceptPlan` carries `new_projects`, `items`, `examples` (vectors). New projects are deduplicated by outcome across parts (two parts of the same new project create one project). One correction example per edited part, with the part's fragment as text.

## Risks

- The coverage heuristic may warn on a single-part card whose next action paraphrases the text and whose fragment is not the full text. The prompt asks for the whole item as `text` of a single part; the warning only blocks batch accept.
- More output tokens per answer (fragments); negligible against the 60 s timeout.
