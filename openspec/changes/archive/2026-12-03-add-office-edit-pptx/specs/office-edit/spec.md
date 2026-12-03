## ADDED Requirements

### Requirement: Slide edits keep runs, layouts and masters
PPTX edits SHALL change only the touched slide parts; `replace_text` SHALL replace in the given slide and shape (by name) or in every slide, keeping run formatting; `table_cell` SHALL set the text of a cell of a table on a slide, adding a run before the end-of-paragraph properties when the cell is empty. Slide numbers and shape names SHALL be those `office_read` shows; a named shape missing on the slide SHALL be an error.

#### Scenario: Slide replace text and table cell keep runs
- **WHEN** «5,4 млн» is replaced by «5,6 млн» in shape «Содержимое» of slide 1, the empty cell row 2 col 2 of slide 2's table is set to «990 ₽», and «Тариф» is replaced by «План» everywhere
- **THEN** only the two slide parts change, the bold red run «Выручка: » keeps its properties, the empty cell becomes `<a:r><a:t>990 ₽</a:t></a:r>` before `a:endParaRPr`, the italic header cell reads «План», and a missing shape name is refused
