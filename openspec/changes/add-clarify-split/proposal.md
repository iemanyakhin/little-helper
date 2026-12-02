## Why

The live check of concept scenario 9 (docs/concept.md §3.2) failed. A Telegram capture «купить подарок маме до пятницы, позвонить Олегу насчёт договора после обеда» is one Inbox item (correct: capture has no model), but clarify (`add-tasks-clarify`) answers with one suggestion «Купить подарок маме» and silently drops the second task. The answer schema has room for one card only, and nothing checks that the whole text was used. The scenario expects two next actions (gift `@город` due this Friday; call Oleg `@телефон` today 14:00), confirmed in one action.

## What Changes

- **Split answer**: the clarify answer schema becomes `{parts: [...]}`; each part has the old card fields plus `text`, the verbatim fragment of the item it comes from. The model returns several parts when the item holds several independent actions, one part when it is one thing. The old single-object answer is still read (one part).
- **Due per part**: each part's `due_phrase` must occur in its own fragment (or in the item text when the fragment is not found verbatim) and is resolved by the temporal engine against the capture time, as before. A phrase that is not there is dropped with a warning naming the part.
- **Nothing is dropped silently**: the prompt says every actionable fragment must appear in some part. Code checks coverage word by word; words of the item found in no part make the card `incomplete` with a warning that quotes them. An incomplete card is not accepted by batch accept (the item stays for the user); a single explicit accept still works.
- **Cards show all parts**: `ClarifySuggestion` keeps the flat fields of part 1 (backward compatible) and adds `parts` (all parts, only when there are two or more) and `incomplete`. Single-part cards are unchanged on the wire.
- **Accept all parts in one transaction**: `POST /v1/inbox/{id}/accept`, batch accept, `lh inbox accept` and the `inbox_process` tool create every part (task items, new projects deduplicated by outcome) and mark the Inbox item processed in one transaction. `ClarifyOutcome` keeps `item`/`project` (part 1) and adds `items`/`projects` for multi-part accepts.
- **Edit or reject one part**: `AcceptRequest.parts: [{part: N, edit, done, remember_rule}]` (1-based) edits part N; the top-level `edit`/`done`/`remember_rule` stay a shorthand for part 1. `POST /v1/inbox/{id}/reject` with `{"part": N}` removes part N from the stored card (the last part removes the card, as a plain reject). CLI: `lh inbox accept <id> --part N [edits]`, `lh inbox reject <id> --part N`; the interactive loop shows all parts. Tool: `inbox_process` gets an optional `parts` array; kind `trash` drops a part at accept time.
- Telegram capture is unchanged (no model at capture).

## Capabilities

### New Capabilities
None.

### Modified Capabilities
- `tasks-clarify` (still the open change `add-tasks-clarify`): requirements added for split suggestions, per-part due dates, coverage, multi-part accept, part edit/reject.
- `cli-clarify` (open change `add-tasks-clarify`): part flags and multi-part cards.

## Impact

`lh-proto` `tasks.rs`: `ClarifyPart`, `PartEdit`, `RejectRequest`; new optional fields on `ClarifySuggestion`, `AcceptRequest`, `ClarifyOutcome`, `Rejected` (all skipped when empty, so old clients and single-part cards see the same JSON). `lhd`: `clarify.rs` (schema, prompt, parse, coverage, accept), `store/tasks.rs` (`AcceptPlan` with several items/projects/examples), `clarify_api.rs` (reject body), `tools/clarify.rs`. `lh-client`: reject with a part. `lh-cli`: `--part`. No migration (suggestions are stored as JSON), no new dependencies.
