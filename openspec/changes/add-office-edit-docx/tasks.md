## 1. DOCX

- [x] 1.1 Paragraph/run model and splicing (`words.rs`): `paragraphs`, `replace_in`, `set_text`
- [x] 1.2 `docx.rs`: reader numbering, `replace_text`, `table_cell`, `add_paragraph` (pPr/rPr copy, heading rule, sectPr stripped, style); tests `docx_replace_across_runs_keeps_run_formatting`, `docx_table_cell_and_new_paragraph`
- [x] 1.3 Fixture `fixtures_rich::docx_report` (Heading1, mixed runs, table, quote style, sectPr, header)
- [x] 1.4 Through the agent: test `docx_and_pptx_edits_through_the_agent`

## 2. Checks

- [x] 2.1 fmt, clippy -D warnings, `cargo test --workspace`, `openspec validate --all --strict`
