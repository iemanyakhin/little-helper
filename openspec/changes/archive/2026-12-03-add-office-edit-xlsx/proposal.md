## Why

Phase 6 (concept §5.9.3, ADR 0004): the assistant reads office documents with locators (`add-office-read`) but cannot change them. Users ask «поставь в budget.xlsx факт за декабрь», «добавь строку». Regenerating a workbook loses charts, styles, conditional formatting and number formats, so edits must be typed operations applied surgically, shown as a diff, approved, and undoable.

## What Changes

- **Edit model in `lh-office` (`edit` module)**: typed operations (`set_cell`, `set_formula`, `insert_rows`, `delete_rows`; DOCX/PPTX operations come in `add-office-edit-docx`/`-pptx`) deserialized strictly (unknown fields refused), validated before anything is applied (format, count ≤ 200, text ≤ 32 000 characters, sheets, addresses, ranges), applied to an in-memory copy; the result is the new bytes plus a diff (`locator`, `before`, `after`).
- **Surgical OOXML**: unchanged zip entries are copied raw (same compressed bytes and CRC); inside a changed worksheet only touched rows/cells are rewritten; touched cells keep their style; strings are written inline (sharedStrings untouched); merged cells, conditional formatting, data validation, number formats, theme and properties are kept.
- **XLSX specifics**: formula edits set `fullCalcOnLoad`; the calculation chain is dropped on every edit (Excel rebuilds it); row operations shift formulas on every sheet, defined names, merged ranges, conditional formatting, data validation and hyperlinks, turn references to deleted rows into `#REF!`, and are refused when charts, tables or pivot tables refer to the sheet, or when deleted rows hold a whole merged/conditional range; a shared/array formula master is not overwritten. New cells take the row's or column's format.
- **Versions**: applying keeps the previous file under `<data>/office/versions/<id>/` with `version.json` (path, time, operations, diff, BLAKE3 before/after); the new file is written to a temporary file next to the original, read back with the document reader and renamed over it; nothing is written when the file changed since it was read. Undo restores the previous file, refusing when the file changed after the edit unless forced (then the current file is kept as a copy).
- **Tool `office_edit`** (risk `write`, files inside the allowed roots): invalid operations fail without asking; the approval request's details are a cell/paragraph diff (`office diff: <path> · N change(s)` + `where<TAB>before<TAB>after` lines); the edit is refused if the file changed after the diff was shown.
- **Desktop**: the approval card shows the diff as the prototype's table (Где | Было | Стало, struck-through old values, «Показать все N изменений», «↺ Можно отменить»).
- **CLI** `lh office diff|apply|undo|history` on the local machine (no daemon), `apply` asks for confirmation unless `--yes`.

## Capabilities

### New Capabilities
- `office-edit`: typed operations, validation, surgical XLSX edits, versions and undo, `office_edit`, the desktop diff card.
- `cli-office`: `lh office diff|apply|undo|history`.

### Modified Capabilities
None.

## Impact

- `crates/lh-office/src/edit/` (new: `mod.rs`, `package.rs`, `xml.rs`, `formula.rs`, `xlsx.rs`, `versions.rs`), `fixtures_rich.rs` (feature `fixtures`); deps `serde_json`, `blake3`, `uuid`.
- `crates/lhd/src/files/office_edit.rs` (registered next to `office_read`).
- `crates/lh-cli/src/office.rs`, `main.rs`.
- `apps/desktop/ui`: `format.ts` (`parseOfficeDiff`), `view-models.ts`, `components/lh/office-diff.tsx`, `approval-card.tsx`, `strings.ts`, `screens.css`.
