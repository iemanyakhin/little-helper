## Context

The DrawingML text model (`a:p` → `a:r` → `a:t`) is the same shape as WordprocessingML, so `words.rs` serves both. Slide parts come from `p:sldIdLst` and the presentation relationships (as in the reader).

## Decisions

- A paragraph belongs to the innermost `p:sp`/`p:graphicFrame` around it; its name is the first `p:cNvPr@name` inside. `shape` filters by that name; a named shape that is not on the given slide is an error.
- `a:t` gets no `xml:space` attribute (DrawingML text is not whitespace-collapsed).
- Table cells: the n-th `a:tbl` of the slide; rows/cells are direct children; a cell paragraph without runs gets `<a:r><a:t>…</a:t></a:r>` before `a:endParaRPr`, which must stay last.
- Edits for one slide accumulate in memory across operations; each slide part is written once.
