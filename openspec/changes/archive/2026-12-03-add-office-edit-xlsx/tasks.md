## 1. Edit model (lh-office)

- [x] 1.1 `edit::Op` (strict serde), `CellValue`, `Change`, `Plan`, `validate`, `plan`/`plan_bytes`, `describe`; test `invalid_operations_are_refused_before_anything_changes`, `diff_text_for_approval`
- [x] 1.2 `package::Package`: parts on demand, raw copy of untouched entries, well-formedness check of changed parts
- [x] 1.3 Fixture `fixtures_rich::xlsx_budget` (styles, number format, shared strings, merged cells, conditional formatting, data validation, cross-sheet formula, defined name, calcChain, theme, core properties)

## 2. XLSX

- [x] 2.1 Worksheet split (head/rows/tail), untouched rows and cells keep bytes, `set_cell`/`set_formula` keeping `s`, inline strings, shared/array masters protected, new cells styled like the row/column; tests `set_cell_keeps_style_and_untouched_parts`, `new_cells_take_the_row_or_column_format`
- [x] 2.2 `fullCalcOnLoad`, calcChain removal (part, relationship, content type); test `set_formula_requests_recalculation`
- [x] 2.3 Formula tokenizer and shifting (`formula.rs`), row operations over sheets, defined names, merged/conditional/validation/hyperlink ranges, refusals; tests `insert_rows_shifts_formulas_and_ranges`, `delete_rows_shows_the_deleted_row_and_shrinks_ranges`, `row_operations_refuse_what_they_cannot_keep`, `formula::tests::*`

## 3. Versions

- [x] 3.1 `Versions::apply/commit/undo/list/get/last_for`, atomic replace with read-back and hash check; tests `apply_keeps_the_previous_version_and_undo_restores_it`, `undo_refuses_when_the_file_changed_after_the_edit`, `apply_writes_nothing_when_the_file_changed_meanwhile`

## 4. Tool and CLI

- [x] 4.1 `office_edit` (lhd `files/office_edit.rs`): allowed roots, validation in `prepare_in`, diff details, file hash between card and call; tests `approval_card_shows_the_cell_diff_and_apply_keeps_a_version`, `invalid_edit_fails_without_asking`, `file_changed_after_the_diff_is_not_overwritten`
- [x] 4.2 `lh office diff|apply|undo|history`; tests `office_apply_and_undo_from_the_cli`, `office_cli_refuses_invalid_operations`

## 5. Desktop

- [x] 5.1 `parseOfficeDiff`, approval view model, `OfficeDiffTable` (prototype table), undo line; Vitest `card shows the cell table, the undo line and all rows on demand` (office-diff.test.tsx)
- [x] 5.2 WebKit e2e with axe in both themes: `e2e/office-edit.spec.ts` («Office edit approval in both themes»)

## 6. Checks

- [x] 6.1 Independent readers: edited XLSX/DOCX/PPTX open in openpyxl, python-docx and python-pptx (values, number formats, merged/conditional/validation ranges, run formatting) — manual check 2026-12-02 (LibreOffice is not installed on this Mac)
- [x] 6.2 fmt, clippy -D warnings, `cargo test --workspace`, `openspec validate --all --strict`, UI lint/test/build/e2e
