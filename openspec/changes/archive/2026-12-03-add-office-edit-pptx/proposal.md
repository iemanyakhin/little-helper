## Why

Concept §5.9.3: slides are edited in place — a figure in a shape, a table cell — keeping run styles, layouts and masters.

## What Changes

- PPTX operations in `lh-office::edit`: `replace_text` (a slide and/or a shape by name, or the whole deck) and `table_cell` (slide, table on the slide, row, col).
- Slides are numbered in presentation order and shapes named by `p:cNvPr@name`, as `office_read` shows them; runs keep `a:rPr`; an empty cell gets a run before `a:endParaRPr`.
- Only the touched slide parts change; layouts, masters, media and notes are copied raw.
- Not in this change: `add_slide(layout)`, `duplicate_slide`, notes, images (concept lists them; they need relationship and content-type edits).

## Capabilities

### New Capabilities
None.

### Modified Capabilities
- `office-edit`: PPTX operations (on top of `add-office-edit-xlsx`).

## Impact

- `crates/lh-office/src/edit/pptx.rs` (uses `words.rs` from `add-office-edit-docx`); fixture `fixtures_rich::pptx_deck`.
