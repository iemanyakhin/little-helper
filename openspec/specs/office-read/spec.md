# office-read Specification

## Purpose
Reading Office documents and PDFs into blocks with locators (sheet!cell, page, slide), including OCR for scans and pictures, through read-only office tools with limits.

## Requirements

### Requirement: Documents read into blocks with locators
The system SHALL read XLSX/XLSM/XLS/ODS, DOCX, PPTX, PDF, CSV/TSV, Markdown and text files into ordered blocks, each with a locator: a sheet or A1 range, a slide and shape, slide notes, a PDF page, a paragraph (numbered among non-empty body paragraphs, with its heading), a table row, or a line range. Spreadsheet rows SHALL show cells as `<address>: <value>` with the formula next to its cached value, or the formula alone when no value is cached.

#### Scenario: Spreadsheet rows with cell locators
- **WHEN** a workbook with sheet «Лист1», header «Статья | План | Факт» and a total row 3 with formulas and cached values is read
- **THEN** the first block summarizes the sheet (range `A1:C3`, header, 2 formulas), and the total row's block has locator `Лист1!A3:C3`, text containing `C3: 380000 (=SUM(C2:C2))` and the header row as context

#### Scenario: Formula without cached value
- **WHEN** a workbook cell holds a formula with no cached value
- **THEN** the row block shows `C1: =A1+B1`

#### Scenario: Word paragraphs and tables
- **WHEN** a DOCX with headings «1. Итоги» and «2. Данные», paragraphs and a table is read
- **THEN** the paragraph under «2. Данные» has locator «§ 2. Данные › абзац 4», the table's second row is `table 1 row 2` with text `Выручка | 5 400 000` and the first row as context, and table paragraphs do not shift the paragraph numbers

#### Scenario: Slides, shapes, tables and notes
- **WHEN** a PPTX whose slide 2 has title «Тарифы», a body shape «Содержимое», a table and notes is read
- **THEN** the body block is `слайд 2 › «Содержимое»` with the title as context, the table is one block of rows, the notes are `notes 2`, and slide-number placeholders give no blocks

#### Scenario: PDF text per page
- **WHEN** a two-page PDF is read
- **THEN** text of page 2 has locator `page 2` and the citation `c.pdf, стр. 2`

#### Scenario: CSV, Markdown and text
- **WHEN** a semicolon CSV, a Markdown file with headings and a Windows-1251 text file are read
- **THEN** CSV rows have cell locators (`A3:B3`), Markdown paragraphs have line locators under their heading, and the Windows-1251 text is decoded

### Requirement: Citations point at the matching cell
Searching inside a document SHALL match RU/EN word forms, rank blocks by the number of distinct query words they contain, and give each match the most precise locator: for a spreadsheet row, the cell containing the most query words. Citations SHALL have the form `<file name>, <locator label>`, e.g. «Бюджет.xlsx, Лист1!B12».

#### Scenario: Search cites the cell
- **WHEN** «итоговый бюджет» is searched in the sample budget workbook
- **THEN** the first match cites «Бюджет.xlsx, Лист1!A4», and searching `1234500` cites `Лист1!C4`

### Requirement: Read limits
Reading SHALL refuse unsupported types and files larger than the size limit (default 50 MiB), stop adding blocks at the character limit (default 2 million) with a truncation note, fail with a timeout when the time budget (default 30 s) is spent, guard against oversized decompressed package parts, and turn parser failures (including panics) into errors.

#### Scenario: Size and character limits
- **WHEN** a text file larger than the size limit is read, and the same file with a 50-character limit
- **THEN** the first read fails as too large and the second returns the first blocks with a truncation note

#### Scenario: Unsupported and broken files
- **WHEN** an `.exe`, a `.docx` that is not a zip and a garbage PDF are read
- **THEN** the first is unsupported and the others fail or give no blocks, without crashing

#### Scenario: Read respects the time budget
- **WHEN** a small file is read with a 5-second budget
- **THEN** it is read completely within the budget

#### Scenario: Selector picks blocks
- **WHEN** `office_read` asks for `Лист1!A4:C4` or `slide 2`
- **THEN** only the sheet summary and row 4, or only blocks of slide 2, are selected

### Requirement: Office tools
The tools `office_read {path, locator?, offset?}` and `office_search {path, query}` SHALL have risk `read`, run without approval (also after an untrusted result in the same turn), mark their output untrusted, accept files inside the allowed roots or files covered by the file index, refuse other paths, and print locators the model is told to cite as «file, locator».

#### Scenario: Office tools read with locators
- **WHEN** the model calls `office_read` on the sample budget with locator `Лист1` and `office_search` with «итоговый бюджет»
- **THEN** the output lists `[Лист1!A4:C4] …` lines and the citation «Бюджет.xlsx, Лист1!A4»

#### Scenario: Office tools run without approval after an untrusted result
- **WHEN** in one turn the model reads a web page or file (untrusted) and then calls `office_read`
- **THEN** `office_read` runs without an approval request

#### Scenario: Office read refuses paths outside roots
- **WHEN** `office_read` is called on a file outside the allowed roots that is not indexed
- **THEN** the call fails with an error naming the path

### Requirement: OCR for scans and pictures
Pictures (`png`, `jpg`, `jpeg`, `tif`, `tiff`, `heic`, `bmp`, `gif`, `webp`) SHALL be a format of kind `image`, read through text recognition; PDF pages without a text layer SHALL be recognized (at most 50 per read). Recognized blocks SHALL have the locator `OcrPage` (key `page N`, label «стр. N (OCR)») and the document SHALL warn that the text was recognized. The file index SHALL NOT index pictures.

#### Scenario: Scanned pages and images are read through OCR
- **WHEN** an OCR engine exists and a generated picture with «Invoice 4217 total» and a two-page PDF made of that picture are read
- **THEN** the picture's block is at «скан.png, стр. 1 (OCR)» with an OCR warning, and the PDF has the text on `OcrPage` 1 and 2 («стр. 2 (OCR)»)

### Requirement: OCR engines
The engine SHALL be Apple Vision through `osascript` on macOS, otherwise Tesseract (`pdftoppm` renders PDF pages); `LH_OCR=off` SHALL disable recognition and `LH_OCR=tesseract` SHALL skip Vision. Without an engine a picture SHALL fail with a message naming what to install and a scanned PDF SHALL get a warning.

#### Scenario: Engine choice
- **WHEN** the engine is chosen on macOS with osascript, with `LH_OCR=tesseract`, with `LH_OCR=off`, and on Linux with Tesseract without and with nothing
- **THEN** it is Apple Vision, Tesseract, none, Tesseract for images only, and none
