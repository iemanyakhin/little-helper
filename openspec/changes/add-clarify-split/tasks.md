# Tasks

## 1. Wire types and storage

- [x] 1.1 `lh-proto`: `ClarifyPart`, `PartEdit`, `RejectRequest`; `ClarifySuggestion.parts|incomplete`, `AcceptRequest.parts`, `ClarifyOutcome.items|projects`, `Rejected.part` (skipped when empty)
- [x] 1.2 `AcceptPlan` with several projects, items, examples (one transaction)

## 2. Pipeline

- [x] 2.1 Schema `{parts: [...]}`, prompt (split rule, never drop content), parse (old shape = one part)
- [x] 2.2 Due phrase per part (fragment, else item text), coverage check, `incomplete`
- [x] 2.3 Accept all parts, per-part edits, part reject, batch accept refuses incomplete cards
- [x] 2.4 Tool `inbox_process` `parts`, approval lists parts

## 3. CLI

- [x] 3.1 `lh inbox accept --part N`, `lh inbox reject --part N`, cards print parts, interactive edit asks the part

## 4. Tests

- [x] 4.1 Unit (`clarify.rs`): `schema_is_strict_and_has_no_date_field`, `split_answers_are_parsed`, `coverage_finds_dropped_words`; store `accept_is_one_transaction_and_examples_are_capped`
- [x] 4.2 HTTP (`crates/lhd/tests/clarify.rs`): `two_part_split`, `single_item_unchanged`, `part_phrase_not_in_its_text_dropped`, `dropped_task_flagged`, `accept_creates_two_tasks_atomically`, `reject_one_part`, `edit_one_part`, `scenario_9_end_to_end`, `process_a_split_item_through_the_agent`
- [x] 4.3 CLI (`crates/lh-cli/tests/clarify.rs`): `multi_part_card_from_the_command_line`, `interactive_split_card_accepts_all_parts`

## 5. Live check

- [x] 5.1 `lh inbox clarify --json` on the real scenario-9 Inbox item (gpt-6-luna), not accepted. 2026-12-02 09:37 MSK: the original Telegram item was already processed, so a fresh copy was captured with `lh capture` (01a23579-5a76-772d-a1f9-f18e9b3c0bab, left in the Inbox for the user). One call, two parts, no warnings: «Купить подарок маме» @город due 2026-12-04 («до пятницы»); «Позвонить Олегу насчёт договора» @телефон due 2026-12-02T14:00+03:00 («после обеда»).
