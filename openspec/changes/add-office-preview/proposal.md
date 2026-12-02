## Why

ADR 0004 / concept §5.9.3: before approving an edit the user should see the document before and after, rendered by LibreOffice headless, when it is installed. `lh doctor` already warns when it is missing.

## What Changes

- `lh-office::preview`: find `soffice` (PATH, Homebrew/system folders, the macOS app bundle) and `pdftoppm`; Little Helper's own LibreOffice profile under `<cache>/office/lo-profile` with `OOXMLRecalcMode=0`/`ODFRecalcMode=0` (formulas recalculated on load); one conversion at a time; each job in its own folder; a 60 s timeout that kills the process; success only when the PDF exists; one page rendered to PNG at 80 dpi (the slide of the first change for decks), or the PDF when poppler is missing.
- `office_edit` adds `preview before: <png>` / `preview after: <png>` lines to the approval details when LibreOffice is installed; a failed preview is a note, never a failed edit. The desktop card lists the preview files in Extended mode.

## Capabilities

### New Capabilities
- `office-preview`: before/after previews of office edits.

### Modified Capabilities
None.

## Impact

- `crates/lh-office/src/preview.rs`; `crates/lhd/src/files/office_edit.rs` (previews in `prepare_in`, blocking work through `block_in_place`).
- Not done: a warm LibreOffice instance (ADR 0004 item 4), images inline in the card (needs a Tauri asset scope), fit-to-width for spreadsheets.
