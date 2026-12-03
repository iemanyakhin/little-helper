## Why

Phase 4 (concept §5.9.1, ADR 0004, scenario 8 «…загрузи эти 5 PDF и XLSX и дай сводку с цифрами и ссылками на страницы»): the assistant has to read office documents and say exactly where a figure came from — a cell, a slide, a page — instead of «somewhere in the file». Today `fs_read` refuses binary files and `shell_read` can only run what is installed. The file index (`add-file-index`) and the search screen (`add-search-ui`) need the same reader.

## What Changes

- **New crate `lh-office`** (pure Rust, read-only): XLSX/XLSM/XLS/ODS through calamine (cached values *and* formulas, ISO dates), DOCX and PPTX through zip + quick-xml (headings, paragraphs, tables, slide shapes by name, tables, speaker notes), PDF text per page through pdf-extract with `pdftotext` (poppler) as a fallback when installed, CSV/TSV (delimiter sniffing, quotes, Windows-1251 fallback), Markdown (sections by headings) and plain text.
- **Blocks with locators**: sheet summary + one block per row with A1 addresses (`A12: Итого | C12: 4500 (=SUM(C2:C11))`, the header row as context), `Лист1!A2:D2`, `slide 3` (shape name), `notes 3`, `page 2`, `paragraph 4` under its heading, `table 1 row 2`, `lines 3-5`. Human labels (`Лист1!B12`, `слайд 3 › «Итоги»`, `стр. 2`, `§ 2. Данные › абзац 4`) and citations (`Бюджет.xlsx, Лист1!B12`). A spreadsheet match is refined to the cell.
- **Limits**: file size (50 MiB), characters (2 M, the rest cut with a note), wall-clock budget (30 s, the read runs on a helper thread and is abandoned on timeout), decompressed XML part size (100 MiB, zip-bomb guard), parser panics become errors.
- **Tools** `office_read` (whole file, a sheet, a range, slides, pages, paragraphs; paging by `offset`) and `office_search` (RU/EN word forms inside one file, best places with locators): risk `read`, no approval, untrusted output; like `shell_read`, they keep running without approval after untrusted content in the turn. Both read files inside the allowed roots or files the index covers; descriptions tell the model to cite «file, locator».
- **Fixtures** (feature `fixtures`): minimal XLSX/DOCX/PPTX/PDF writers and the scenario-8 sample project, so tests generate their files (no binary blobs in git).

Out of scope: editing (Ф6, ADR 0004), OCR of scanned PDFs, Numbers/Keynote/Pages, DOCX headers/footers/footnotes/comments, PPTX masters, embedded charts' data.

## Capabilities

### New Capabilities
- `office-read`: reading documents into blocks with locators, limits, `office_read` and `office_search`.

### Modified Capabilities
None.

## Impact

- New crate `crates/lh-office` (deps: calamine, zip, quick-xml, pdf-extract, encoding_rs).
- `crates/lhd/src/files/tools.rs` (tools; registered in `Daemon::open` next to the project tools).
