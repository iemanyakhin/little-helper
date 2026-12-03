# file-index Specification

## Purpose
The local full-text index of the user's documents: roots and ignore rules, chunks with locators, Russian and English ranking, incremental updates via a file watcher, the index API and the `files_search` tool.

## Requirements

### Requirement: Index roots and ignore rules
The daemon SHALL index supported documents (spreadsheets, Word, PowerPoint, PDF, CSV, Markdown, text) under the `index.roots` folders and every registered workspace project folder. It SHALL skip what `.gitignore`, `.ignore` or `.lhignore` exclude (also outside git and inside ignored folders), hidden entries unless allowed, files above `index.max_file_mb`, Office lock files, other types, and Little Helper's own and secret folders, which SHALL also be refused as roots.

#### Scenario: Ignore rules
- **WHEN** a root holds a normal file, a file in a `.gitignore`d folder, a file matching a `.gitignore` pattern, a hidden folder, an Office lock file, a file above the size limit, a code file, a file named in `.lhignore` and an excluded folder
- **THEN** only the normal file is indexed, and re-checking the ignored paths one by one does not index them either

#### Scenario: Project folders are indexed automatically
- **WHEN** a workspace project is created through the API and the index syncs
- **THEN** the project's folder is listed as a root with source `project`, and its files are found by a search filtered by that project

### Requirement: Chunks with locators
Each indexed file SHALL be split into chunks of about 1500 characters that never cross a sheet, slide, page or section and start with the context of their first block; every hit SHALL carry the locator of its best-matching line (the cell for spreadsheet rows), a citation `<file>, <locator>`, a snippet and highlight ranges.

#### Scenario: Scenario 8 budget cited by cell
- **WHEN** the sample project (budget workbook, report, presentation, PDF, CSV, notes) is indexed and «итоговый бюджет» is searched
- **THEN** the first hit is «Бюджет.xlsx, Лист1!A4» with the total in its snippet, and searching `1234500` cites «Бюджет.xlsx, Лист1!C4» and the PDF's «стр. 2»

### Requirement: Search ranking in Russian and English
Search SHALL match Russian and English word forms by stems, rank chunks containing more of the query words higher, count file-name matches, and filter by workspace project, kind and folder.

#### Scenario: Search ranking RU/EN
- **WHEN** «тарифа Альфы», «agreements», «итоговый бюджет» and «заметки» are searched in the indexed sample project plus a note mentioning only «бюджеты»
- **THEN** the presentation slide 2, the PDF page 1, the budget workbook (above the note) and the file «Заметки.md» come first respectively

#### Scenario: Filters by project and kind
- **WHEN** two projects with the same files are indexed and a search is filtered by the second project, by kind `pdf`, or by the first folder
- **THEN** every hit belongs to that project, kind or folder

### Requirement: Incremental updates
A sync SHALL read only files whose size or modification time changed and whose content hash differs (or whose projects changed), SHALL only record the new time for files whose content is the same, SHALL drop files that were deleted, became ignored or left every root, and SHALL keep the index across daemon restarts. Files that fail to read SHALL be recorded as errors without stopping the sync.

#### Scenario: Incremental update on file change
- **WHEN** an indexed folder is synced again without changes, after one file's content changes, after it is rewritten with the same content, after it is deleted, after reopening, and with its root removed
- **THEN** the syncs read 0, 1 and 0 files (the rewrite counts as unchanged), the deleted file's text is no longer found, the reopened index still holds the files, and removing the root drops them all

#### Scenario: Broken files are errors, not failures
- **WHEN** a folder with a broken DOCX and a good file is synced
- **THEN** both are recorded, the DOCX with its error in the status, and the good file is searchable

### Requirement: File watcher
While `index.watch` is on, the daemon SHALL watch the roots and, after changes settle (1.5 s without events, at most 10 s), re-check the changed paths: new and changed files are indexed, removed files and folders dropped.

#### Scenario: Watcher picks up changes
- **WHEN** a file is created in a watched root and later deleted
- **THEN** its text becomes searchable without a manual sync and disappears after the deletion

### Requirement: Index settings
`settings.yaml` SHALL accept `index: {enabled, roots, max_file_mb, include_hidden, watch}` with defaults `true`, `[]`, `50`, `false`, `true`; roots SHALL be absolute or start with `~/`, and `max_file_mb` SHALL be between 1 and 1024. Changing an `index.*` key SHALL start a sync; `enabled: false` SHALL empty the index and stop the watcher.

#### Scenario: Index settings validation
- **WHEN** `index.roots` is patched with a relative path or `index.max_file_mb` with 0
- **THEN** the patch is refused with the key named

### Requirement: Index API
The daemon SHALL serve `GET /v1/index` (state, progress, counts, size, watcher, last report, roots with source and counts, recent read errors), `POST|DELETE /v1/index/roots`, `POST /v1/index/rebuild` (202), `GET /v1/index/file?path=` (200 only for indexed files), SSE `GET /v1/index/events` (`progress`, `done`, `updated`) and `GET /v1/search?q=&project=&kind=&path=&limit=` with hits grouped by file; `/v1/health` SHALL list `files`.

#### Scenario: Index API round trip
- **WHEN** a folder with the sample files is added through `POST /v1/index/roots`, the index syncs, and `GET /v1/search?q=итоговый бюджет` is called
- **THEN** the status lists the root with 6 files, the search groups hits by file with «Бюджет.xlsx, Лист1!A4» first, `GET /v1/index/file` answers 200 for that file and 404 for a file outside the index, and removing the root empties the index

#### Scenario: Index progress over SSE
- **WHEN** a client follows `/v1/index/events` while a rebuild runs
- **THEN** it receives `progress` events and a `done` event with the report

### Requirement: files_search tool
The tool `files_search {query, project?, kind?, limit?}` SHALL search the index with risk `read`, no approval (also after an untrusted result in the turn), untrusted output, `project: "current"` meaning the thread's workspace project, and print each file with its hits as citations, locators and snippets.

#### Scenario: Ask about the budget through the agent
- **WHEN** the model answers «итоговый бюджет» by calling `files_search` and then `office_read`
- **THEN** neither call asks for approval and the tool output cites «Бюджет.xlsx, Лист1!A4»

### Requirement: Index performance
On the reference Mac (MacBook Pro M4, release build) indexing 1,000 small documents SHALL take under 60 seconds and the 95th percentile of search latency SHALL be under 100 ms.

#### Scenario: Performance 1000 files
- **WHEN** 1,000 generated XLSX, DOCX, PPTX, PDF and Markdown files are indexed and 200 queries run
- **THEN** indexing takes under 60 s and the query p95 is under 100 ms
