## ADDED Requirements

### Requirement: Word edits keep runs and parts
DOCX edits SHALL change only the touched text nodes or inserted paragraph of `word/document.xml`, keep each run's formatting (a match spanning runs takes the first run's), and use `office_read` numbering. `replace_text` SHALL replace every occurrence (in one paragraph when given); `table_cell` SHALL set a cell's text; `add_paragraph` SHALL insert after a body paragraph, formatted like it (or like the next body paragraph after a heading; no section break) or with a given style.

#### Scenario: Word replace across runs keeps run formatting
- **WHEN** «за ноябрь выросла» is replaced by «за декабрь выросла» in paragraph 2, whose words are in a plain, a bold and an italic run
- **THEN** only `word/document.xml` changes, the plain run reads «Выручка за декабрь выросла», the bold run « на 12%» keeps `<w:b/>`, the diff is `paragraph 2` before → after, and the reader returns the new text

#### Scenario: Word table cell and new paragraph
- **WHEN** table 1 row 2 col 2 is set to «5 600 000», a paragraph is added after paragraph 2 and another after the heading «1. Итоги»
- **THEN** the cell keeps its run size, both new paragraphs are body paragraphs justified like paragraph 2, the document still has one section break, and the reader shows them as paragraphs 2 and 4 and the row as «Выручка | 5 600 000»

#### Scenario: Word and slide edits through the agent
- **WHEN** the model calls `office_edit` on a report (replace in paragraph 2, a table cell) and on a deck, and the user approves the report and denies the deck
- **THEN** the report's card lists `paragraph 2` and `table 1 row 2 col 2` with before and after, the report is edited with one version kept, and the deck is unchanged
