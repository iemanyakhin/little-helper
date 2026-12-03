## 1. PPTX

- [x] 1.1 `pptx.rs`: slide order, shape names, `replace_text` (slide/shape/all), `table_cell`; test `pptx_replace_text_and_table_cell_keep_runs`
- [x] 1.2 Fixture `fixtures_rich::pptx_deck` (title, styled runs, table with an empty cell, layout, master)
- [x] 1.3 Through the agent: covered by `docx_and_pptx_edits_through_the_agent` (deck card, deny)

## 2. Checks

- [x] 2.1 fmt, clippy -D warnings, `cargo test --workspace`, `openspec validate --all --strict`
