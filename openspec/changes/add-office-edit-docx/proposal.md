## Why

Concept §5.9.3: Word documents are edited by operations, not regenerated. Users ask to fix a figure in a report, a table cell, or add a sentence after a paragraph, and expect the styles, runs, sections and headers to stay as they were.

## What Changes

- DOCX operations in `lh-office::edit`: `replace_text` (every occurrence in the document or in one paragraph), `table_cell` (table/row/col), `add_paragraph` (after a paragraph, formatted like it or with a named style).
- Numbering is the reader's (`office_read`): body paragraphs among non-empty ones outside tables, tables among outermost tables, so the model can use the locators it just read.
- Text is changed inside `w:t` nodes only: every run keeps its `w:rPr`; a match spanning runs goes into the first run and is removed from the others; `xml:space="preserve"` is added when the text has edge spaces.
- Only `word/document.xml` changes; every other part (styles, headers, numbering, media) is copied raw.
- The same `office_edit` tool, versions, CLI and approval card as `add-office-edit-xlsx`.

This replaces the Python sidecar planned in ADR 0004 for the MVP: the reader is already in Rust, and raw copying keeps other parts byte-identical (python-docx recompresses all of them).

## Capabilities

### New Capabilities
None.

### Modified Capabilities
- `office-edit`: DOCX operations (added by this change on top of `add-office-edit-xlsx`).

## Impact

- `crates/lh-office/src/edit/docx.rs`, `words.rs`; `docx::heading_styles` made crate-visible.
- Fixture `fixtures_rich::docx_report`.
