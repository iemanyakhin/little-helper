# office-edit Specification

## Purpose
Editing XLSX, DOCX and PPTX documents through typed, validated operations that keep formatting, with versions, undo, and an approval card showing the diff.

## Requirements

### Requirement: Edits are typed operations validated before they apply
The system SHALL express document edits as typed operations (`set_cell`, `set_formula`, `insert_rows`, `delete_rows`, `replace_text`, `table_cell`, `add_paragraph`) with strictly typed fields, and SHALL validate them — format applicability, at most 200 operations, texts at most 32 000 characters, existing sheets, valid A1 addresses, row ranges, paragraph/table/slide numbers — before applying any of them. An invalid edit SHALL change nothing and say what is wrong.

#### Scenario: Invalid operations are refused before anything changes
- **WHEN** an edit names a missing sheet, an invalid address, text starting with «=» in `set_cell`, an operation of another format, a zero row count, no operations, a missing paragraph or table, or an unknown field
- **THEN** planning fails with a message naming the problem (e.g. «no sheet «Нет»; sheets: Бюджет, Итоги») and the file is unchanged

### Requirement: Spreadsheet edits keep formatting
The system SHALL apply XLSX edits surgically: zip entries not touched by the edit SHALL be copied byte-for-byte (same compressed data and CRC); inside a changed worksheet only the touched cells and rows SHALL change; an edited cell SHALL keep its style; merged cells, conditional formatting, data validation, number formats, the theme and document properties SHALL be kept. A new cell SHALL take the row's or column's format.

#### Scenario: Set cell keeps style and untouched parts
- **WHEN** `set_cell Бюджет!C4 = 1800` and `set_cell Бюджет!B4 = «Дом»` are applied to a workbook with styles, shared strings, merged cells, conditional formatting and a calculation chain
- **THEN** the diff is `Бюджет!C4: 1500 → 1800`, `Бюджет!B4: Офис → Дом`, C4 keeps `s="2"`, every part except the sheet, the content types and the workbook relationships is byte-identical, the calculation chain is removed, and the rest of the sheet's text is unchanged

#### Scenario: New cells take the row or column format
- **WHEN** a value is set in a cell that does not exist, in a row with a custom format or a column with a style
- **THEN** the new cell gets that style

### Requirement: Formulas recalculate on open
The system SHALL write formulas as formulas (without a cached value), set `fullCalcOnLoad` on the workbook's calculation properties when a formula is written or shifted, and remove the calculation chain on every edit.

#### Scenario: Set formula requests recalculation
- **WHEN** `set_formula Итоги!B2 = SUM(Бюджет!C3:C6)/4` is applied
- **THEN** the cell holds the formula without a value and `calcPr` has `fullCalcOnLoad="1"`

### Requirement: Row operations shift references
`insert_rows` and `delete_rows` SHALL renumber rows and shift references Excel-style (deleted references become `#REF!`, ranges shrink) on every sheet, in defined names, merged cells, conditional formatting, data validation and hyperlinks. They SHALL be refused when charts, tables or pivot tables refer to the sheet, or when the deleted rows hold a whole merged, conditional, validation or shared/array formula range. A cell edit SHALL NOT overwrite a shared or array formula master.

#### Scenario: Insert rows shifts formulas and ranges
- **WHEN** 2 rows are inserted before row 5 of «Бюджет» whose total `C7 = SUM(C3:C6)` is used by `Итоги!B1 = Бюджет!C7*2` and the name `Итого`
- **THEN** the total is `C9 = SUM(C3:C8)`, `Итоги!B1 = Бюджет!C9*2`, `Итого = Бюджет!$C$9`, conditional formatting and validation cover rows 3–8, the merged title stays `A1:C1`, and the diff lists the inserted rows and each changed formula

#### Scenario: Delete rows shows the deleted row and shrinks ranges
- **WHEN** row 4 is deleted
- **THEN** the diff shows `Бюджет!4:4` with its old cells (`A4: Связь | B4: Офис | C4: 1500`), the total becomes `SUM(C3:C5)` and the conditional formatting covers `C3:C5`

#### Scenario: Row operations refuse what they cannot keep
- **WHEN** row 1 holding the whole merged title `A1:C1` is to be deleted
- **THEN** the edit is refused naming the merged range

### Requirement: Versions and undo
Applying an edit SHALL keep the previous file as a version under `<data>/office/versions/<id>/` (operations, diff, BLAKE3 before and after), write the new file atomically (temporary file read back with the document reader, then rename), and write nothing if the file changed since it was read. Undo SHALL restore the previous file and refuse when the file changed after the edit unless forced, keeping the current file in the version folder.

#### Scenario: Apply keeps the previous version and undo restores it
- **WHEN** an edit is applied and then undone
- **THEN** the kept version equals the original file, no temporary file is left, undo restores the original bytes, and a second undo is refused as already undone

#### Scenario: Undo refuses when the file changed after the edit
- **WHEN** the file is saved by another program after an edit and undo is asked
- **THEN** undo is refused and the file is unchanged; with force the original is restored and the other program's file is kept as `current.<ext>`

#### Scenario: Apply writes nothing when the file changed meanwhile
- **WHEN** the file changes between planning and applying
- **THEN** applying fails, the file keeps the other content and no version is recorded

### Requirement: office_edit asks with a cell and paragraph diff
The tool `office_edit` SHALL edit XLSX, DOCX and PPTX files inside the allowed roots with risk `write`. Invalid edits SHALL fail without an approval request. The approval details SHALL be the diff: `office diff: <path> · N change(s)`, then one `where<TAB>before<TAB>after` line per change (at most 60, then `… N more`). The result SHALL name the kept version and how to undo it; if the file changed after the diff was shown, nothing SHALL be written.

#### Scenario: Approval card shows the cell diff and apply keeps a version
- **WHEN** the model calls `office_edit` on «Бюджет.xlsx» with `set_cell Бюджет!C4 = 1800` and `set_formula Итоги!B2`
- **THEN** the approval details are `office diff: …/Бюджет.xlsx · 2 change(s)`, `Бюджет!C4	1500	1800`, `Итоги!B2		=Бюджет!C7/2`; the file is unchanged until approval; after approval the result says «2 change(s): Бюджет!C4, Итоги!B2» with `lh office undo <id>`, and one version is kept

#### Scenario: Invalid edit fails without asking
- **WHEN** the model calls `office_edit` with a missing sheet, an operation of another format, or a path outside the allowed roots
- **THEN** each call fails with the reason and no approval is requested

#### Scenario: File changed after the diff is not overwritten
- **WHEN** the file is saved by another program while the approval card waits, and the user approves
- **THEN** the call fails with «changed after the diff was shown» and the file keeps the other content

### Requirement: Approval card shows the office diff
The desktop approval card for `office_edit` SHALL show the diff as a table «Где | Было | Стало» (old values struck through on the danger tint, new values on the success tint, «—» for an empty side), the first 6 rows with «Показать все N изменений →», the count of changes not listed, the line «↺ Можно отменить: предыдущая версия сохранится», and the title «Изменить документ <file name>»; in both themes without serious accessibility violations.

#### Scenario: Card shows the cell table, the undo line and all rows on demand
- **WHEN** an `office_edit` approval with 11 changes (10 listed) is shown
- **THEN** the table has the three column headers and 6 rows, «Показать все 10 изменений →» shows all 10, the last row strikes `=SUM(D2:D13)` and adds `=SUM(E2:E13)`, and «и ещё 1» is shown

#### Scenario: Office edit approval in both themes
- **WHEN** the card is rendered in WebKit in the light and the dark theme
- **THEN** the diff table and the undo line are shown and axe finds no serious or critical violations

### Requirement: Word edits keep runs and parts
DOCX edits SHALL change only the touched text nodes or inserted paragraph of `word/document.xml`, keep each run's formatting (a match spanning runs takes the first run's), and use `office_read` numbering. `replace_text` SHALL replace every occurrence (in one paragraph when given); `table_cell` SHALL set a cell's text; `add_paragraph` SHALL insert after a body paragraph, formatted like it (or like the next body paragraph after a heading; no section break) or with a given style.

#### Scenario: Word replace across runs keeps run formatting
- **WHEN** «за ноябрь выросла» is replaced by «за декабрь выросла» in paragraph 2, whose words are in a plain, a bold and an italic run
- **THEN** only `word/document.xml` changes, the plain run reads «Выручка за декабрь выросла», the bold run « на 12%» keeps `<w:b/>`, the diff is `paragraph 2` before → after, and the reader returns the new text

#### Scenario: Word table cell and new paragraph
- **WHEN** table 1 row 2 col 2 is set to «5 600 000», a paragraph is added after paragraph 2 and another after the heading «1. Итоги»
- **THEN** the cell keeps its run size, both new paragraphs are body paragraphs justified like paragraph 2, the document still has one section break, and the reader shows them as paragraphs 2 and 4 and the row as «Выручка | 5 600 000»

#### Scenario: Word and slide edits through the agent
- **WHEN** the model calls `office_edit` on a report (replace in paragraph 2, a table cell) and on a deck, and the user approves the report and denies the deck
- **THEN** the report's card lists `paragraph 2` and `table 1 row 2 col 2` with before and after, the report is edited with one version kept, and the deck is unchanged

### Requirement: Slide edits keep runs, layouts and masters
PPTX edits SHALL change only the touched slide parts; `replace_text` SHALL replace in the given slide and shape (by name) or in every slide, keeping run formatting; `table_cell` SHALL set the text of a cell of a table on a slide, adding a run before the end-of-paragraph properties when the cell is empty. Slide numbers and shape names SHALL be those `office_read` shows; a named shape missing on the slide SHALL be an error.

#### Scenario: Slide replace text and table cell keep runs
- **WHEN** «5,4 млн» is replaced by «5,6 млн» in shape «Содержимое» of slide 1, the empty cell row 2 col 2 of slide 2's table is set to «990 ₽», and «Тариф» is replaced by «План» everywhere
- **THEN** only the two slide parts change, the bold red run «Выручка: » keeps its properties, the empty cell becomes `<a:r><a:t>990 ₽</a:t></a:r>` before `a:endParaRPr`, the italic header cell reads «План», and a missing shape name is refused
