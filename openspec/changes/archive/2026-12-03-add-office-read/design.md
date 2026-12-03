## Context

ADR 0004 decided: read with locators, calamine for spreadsheets, OOXML through quick-xml, PDF per page. The spike (`spikes/office/`) used python-pptx/python-docx for reading; this change reads DOCX/PPTX in Rust instead (no Python sidecar needed for reading; the sidecar stays for editing in Ф6).

## 1. One block model for every format

`Block { locator, kind, text, context, unit }`. `unit` (sheet, slide, page, section) is a chunking boundary for the index; `context` is what a reader needs next to a block shown alone (the header row of a sheet, the slide title, the section heading). Locators have a machine form (`Locator::key`, parsed back by `Selector::parse` for `office_read {locator}`) and a localized label/citation (`Locator::label`, `Locator::cite`).

Spreadsheet rows carry A1 addresses in their text (`B12: 1234500`): the model can cite a cell without counting columns, and `refine` picks the cell holding the most query stems — a search hit in a row becomes `Лист1!B12`, not `A12:D12`.

## 2. Formulas and cached values

calamine returns cached values (`<v>`) and formula text separately; both are shown (`4500 (=SUM(C2:C11))`). A formula without a cached value (files written by openpyxl and similar) shows the formula alone. Recalculation is not attempted (ADR 0004: values after an edit come from the LibreOffice preview in Ф6).

## 3. DOCX and PPTX by streaming XML

DOCX: `word/styles.xml` maps style ids to heading levels (`heading N`, `Заголовок N`, `Title`, outline level); `word/document.xml` is streamed: body paragraphs are numbered among non-empty ones (headings included; table paragraphs not), tables become one block per row with the first row as context, nested tables fold into their cell. Deleted text (`w:delText`) and field codes (`w:instrText`) are skipped because only `w:t` is read.

PPTX: slide order from `p:sldIdLst` + relationships; each `p:sp`/`p:graphicFrame` is a shape named by `p:cNvPr@name`; the title placeholder comes first and is the context of the others; tables row by row; notes from the slide's `notesSlide` relationship. Slide number, date, footer and slide image placeholders are skipped.

## 4. PDF

pdf-extract (pure Rust on lopdf) returns text per page; when it fails (some fonts, broken files) or finds no text and `pdftotext` is installed (looked up on PATH and the Homebrew/system folders, because a launchd service has a short PATH), `pdftotext -layout` is used (form feeds split pages; it is killed at the time budget). Pages become paragraph blocks (blank lines; ≤ 1500 characters). pdfium-render (concept table) was not chosen: it needs a native library download. Scanned PDFs give no text until OCR (later change).

## 5. Limits

`Limits { max_bytes: 50 MiB, max_chars: 2 M, timeout: 30 s }`. The read runs on a helper thread; the caller waits at most the budget + 1 s and gets `Timeout` (the thread is abandoned, which is acceptable for a rare pathological file and better than blocking the agent). Readers also check the deadline between units. Panics in third-party parsers are caught.

## 6. Tools

`office_read {path, locator?, offset?}` prints `[locator] text` lines (≤ 24 000 characters, then a note with the next `offset`), the context line once, truncation notes and warnings, and the citation rule. `office_search {path, query}` scores blocks by the number of distinct query stems (the memory search's RU/EN stemmer), at most 30 matches with citations and snippets. Both are `read` with untrusted output: no approval, and the "external after untrusted asks" rule (agent-loop) does not apply to them — reading more of the user's own files after reading a web page is not a risk the user needs to approve. Paths: inside `tools.fs.roots` (same policy and deny-list as `fs_read`) or an indexed file (folders the user chose for the index).
