## 1. Crate lh-office

- [x] 1.1 Block/locator model, labels and citations (RU/EN), `Selector::parse`, A1 helpers, `refine`, `search`, snippets; unit tests `a1_notation`, `selector_parsing`, `labels_and_citations`, `snippet_cuts_around_the_match`
- [x] 1.2 Spreadsheets (calamine): summary + rows with addresses, cached values and formulas, dates; tests `spreadsheet_rows_with_cell_locators`, `formula_without_cached_value`, `search_cites_the_cell`
- [x] 1.3 DOCX (styles → headings, paragraphs, tables); test `word_paragraphs_and_tables`
- [x] 1.4 PPTX (slide order, shapes by name, tables, notes, noise placeholders skipped); test `slides_shapes_tables_and_notes`
- [x] 1.5 PDF (pdf-extract, `pdftotext` fallback, page paragraphs); test `pdf_text_per_page`
- [x] 1.6 CSV/Markdown/text (delimiters, quotes, Windows-1251); test `csv_markdown_and_text`
- [x] 1.7 Limits (size, characters, time budget, part size, panics); tests `size_and_character_limits`, `unsupported_and_broken_files`, `read_respects_the_time_budget`, `selector_picks_blocks`
- [x] 1.8 Fixtures (feature `fixtures`): XLSX/DOCX/PPTX/PDF writers, scenario-8 sample project

## 2. Tools

- [x] 2.1 `office_read`, `office_search` (read, untrusted output, allowed roots or indexed files); tests `office_tools_read_with_locators`, `office_tools_run_without_approval_after_untrusted_result`, `office_read_refuses_paths_outside_roots`

## 3. Checks

- [x] 3.1 fmt, clippy -D warnings, `cargo test --workspace`, `openspec validate --all --strict`
