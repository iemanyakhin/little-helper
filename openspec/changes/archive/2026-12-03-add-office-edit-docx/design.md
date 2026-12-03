## Context

`add-office-edit-xlsx` brings the plan/apply/versions machinery. This change adds Word operations on top of it.

## 1. Paragraph model shared with PPTX (`words.rs`)

One pass over the part's elements (byte offsets from quick-xml) gives paragraphs (`p`) with their ancestors and their text nodes (`t` directly inside a run `r`; deleted text `w:delText` and field codes are not text nodes). An edit is a list of byte-range replacements spliced into the original text, so everything outside the touched nodes keeps its bytes.

`replace_in`: the paragraph's text is the concatenation of its nodes; for each match, the replacement is written where the match starts and the matched characters are removed from all nodes. Runs that end up empty stay (they keep their formatting and are harmless). `set_text` (table cells) puts the text into the first node and empties the others; a cell without a run gets one.

## 2. Numbering

Body paragraphs are paragraphs with no paragraph or table ancestor and non-blank text — exactly what the reader numbers. Tables are `tbl` elements without a `tbl` ancestor; rows/cells are direct children. Operations apply in order: a later operation sees the paragraphs an earlier `add_paragraph` inserted (documented in the tool description).

## 3. add_paragraph formatting

The new paragraph copies the anchor's `w:pPr` (without `w:sectPr`, which would start a new section) and the anchor's first run's `w:rPr`. After a heading (style mapped to a heading level in `styles.xml`, or an outline level), it copies the next body paragraph instead, so text added after «1. Итоги» is body text, not another heading. `style` overrides with `<w:pStyle w:val=…/>`.

## Risks

- Tracked changes: text inside `w:ins` runs is edited like any run, without a revision mark. Track-changes mode is a later option (concept §5.9.3).
- A match across a `w:tab`/`w:br` is not found (only `w:t` text is matched); the error says the text was not found, and the model can match a shorter piece.
