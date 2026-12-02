## Context

ADR 0004 decided: XLSX is edited in Rust on `zip` + `quick-xml`, other entries copied raw, atomic replace, `fullCalcOnLoad`, calcChain removal; PPTX/DOCX in a Python sidecar for the MVP. The reader (`add-office-read`) already parses DOCX/PPTX in Rust, so this phase edits all three formats in Rust (see `add-office-edit-docx`): no Python runtime, and unchanged parts stay byte-identical instead of being recompressed by Python's `zipfile`.

## 1. Plan, then apply

`edit::plan(path, ops)` never writes: it validates, applies the operations to an in-memory package and returns `Plan { changes, parts, bytes }`. The tool calls it in `prepare` (to build the approval card) and again in `call`; `Versions::commit` writes. Plans are cheap (milliseconds for typical files; the whole file is ≤ 50 MiB as for reading).

## 2. Package rewriting

`package::Package` reads parts on demand and records changed/removed parts; `finish` walks the original central directory in order and calls `raw_copy_file` for every untouched entry, so its local header, compressed bytes and CRC are identical. Changed parts are deflated anew. Every changed part must be well-formed XML before the plan is returned. A part set back to its original text is not counted as changed.

## 3. Worksheets

A worksheet is split into `head` (up to `<sheetData>`), rows and `tail` (from `</sheetData>`). Each row keeps its original bytes until touched; a touched row is re-serialized from its start tag, its cells (each kept as original bytes unless edited) and the whitespace between them. Cells are written with their `s` (style) attribute; text as `t="inlineStr"` (no sharedStrings rewrite, which would renumber indexes used elsewhere); numbers without exponent noise; booleans as `t="b"`. A missing row/cell is inserted in order. A namespace prefix (`x:`) is kept.

Row operations: a small formula tokenizer (string literals, quoted/unquoted sheet prefixes, `$` references, ranges, whole-row ranges, function names, structured references) shifts references Excel-style. It runs on every sheet's formulas (unqualified references only on the edited sheet), defined names, and the tail's `ref`/`sqref` attributes and `<formula>` texts. Charts, tables and pivot caches are not rewritten, so a row operation that would need it is refused with a message suggesting cell edits. Deleting all rows of a merged/conditional/validation range is refused (Excel would delete the range; silently dropping formatting is worse than asking).

## 4. Recalculation

`set_formula`, and any row operation that changes a formula, set `fullCalcOnLoad="1"` on `calcPr` (added at its schema position if missing). Cached values of edited formulas are dropped (the new cell has no `<v>`), shifted formulas keep their cached value until Excel recalculates. `xl/calcChain.xml` and its relationship/content-type entries are removed on every edit: a stale chain makes Excel «repair» the file.

## 5. Versions

`<data>/office/versions/<uuid v7>/before.<ext>` + `version.json`. `uuid v7` sorts by time, so `list` is newest-first by id. `commit` writes the temporary file `.<name>.lh-tmp-<id>.<ext>` next to the target (same file system, so `rename` is atomic), copies permissions, reads it back with `lh_office::read_now` (an edit that breaks the reader never lands), compares the target's BLAKE3 with the planned original, then renames. Undo uses the same path with the kept bytes. Versions are kept until removed by hand (cleanup policy is a later change; files are small relative to the 50 MiB cap).

## 6. The tool and the card

`office_edit` resolves paths through the file tools' policy (allowed roots, secret folders refused) and only edits existing files. `prepare_in` stores the file's BLAKE3 by `thread/call`; `call` refuses if the file changed since the card was shown (the user approved a diff, not «whatever is there now»). The details text format is stable and parsed by the desktop (`parseOfficeDiff`): header line, tab-separated rows (tabs/newlines in values become spaces, values cut to 160 characters, at most 60 rows, then `… N more`), optional `preview before:`/`preview after:` lines (`add-office-preview`). The CLI and Telegram show the same text as is.

## 7. CLI without the daemon

`lh office` works on local files with the same library and version folder (`lh_office::edit::versions_dir(paths.data)`), so it also works when the service is stopped. `apply` without `--yes` needs an interactive terminal.

## Risks

- Files written by Excel with features not covered by fixtures (shared formulas across inserted rows, `x14` extensions with their own ranges, external links). Row operations shift `<f t="shared" ref>` but not `x14:conditionalFormatting` inside `extLst`; those ranges can end up stale. Mitigation: cell edits (the common case) never touch them; a real-file corpus is still needed (concept §5.9).
- No LibreOffice on this Mac: rendering of edited files is checked with openpyxl/python-docx/python-pptx by hand (see tasks), and by our reader and calamine in tests.
