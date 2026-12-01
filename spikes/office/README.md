# Spike: office preview & edit (concept §5.9)

Time-boxed (~1 h) on MacBook Air M3 8 GB, LibreOffice 26.8.3, 2026-12-01.
Decision record: `docs/adr/0004-office-preview-and-edit.md`.

## Layout

| Path | What |
|---|---|
| `gen/make_fixtures.py` | Generates `fixtures/sample.{xlsx,pptx,docx}` (2 sheets + formulas + chart + cond. formatting; 5 slides incl. table + notes; headings + table + image) |
| `fixtures/sample_lo.xlsx` | `sample.xlsx` round-tripped through LibreOffice: realistic file with `sharedStrings`, cached `<v>` values, no `fullCalcOnLoad` |
| `preview/bench.sh` | soffice → PDF → PNG timings, cold/warm, batch, concurrency (same vs separate profile), qlmanage/sips |
| `preview/warm_uno.py` | Long-lived soffice over UNO — **did not run**: LO's bundled Python is killed (exit 137) on this Mac |
| `xlsx_patch/` | Rust (zip 4 + quick-xml 0.38 + calamine 0.32): `patch`, `verify`, `read` |
| `sidecar/edit_ooxml.py` | python-pptx / python-docx typed edits + per-part comparison |
| `sidecar/read_units.py` | PPTX/DOCX units with locators (JSONL) |

## Commands

```sh
uv run --no-project --with openpyxl --with python-pptx --with python-docx --with pillow gen/make_fixtures.py
./preview/bench.sh
(cd xlsx_patch && CARGO_BUILD_JOBS=2 cargo build --release)
B=xlsx_patch/target/release/xlsx_patch
$B patch fixtures/sample_lo.xlsx out/xlsx/patched_lo.xlsx Sheet1 B3=999.5 'B10==SUM(B2:B7)/6' 'D4==B4*2'
$B verify fixtures/sample_lo.xlsx out/xlsx/patched_lo.xlsx
$B read fixtures/sample.xlsx 20
uv run --no-project --with python-pptx --with python-docx sidecar/edit_ooxml.py
uv run --no-project --with python-pptx --with python-docx sidecar/read_units.py fixtures/sample.pptx fixtures/sample.docx
```

## Results

### Preview (soffice headless)
Tools present: `pdftoppm` (Homebrew poppler), `sips`, `qlmanage`; no ImageMagick.

| Run | xlsx | pptx | docx |
|---|---|---|---|
| cold (fresh profile), loaded machine* | 34.5 s | 17.9 s | 18.1 s |
| warm (profile exists), loaded machine* | 11.0 / 11.3 s | 12.5 / 6.9 s | 23.2 / 8.0 s |
| warm, after reboot (idle-ish) | 0.85–2.2 s (pdf), 3.3 s (csv, first after boot) | 2.0 s | ~1.2 s |
| pdftoppm, 1 page @80 dpi | 0.22 s | 0.15 s | 0.50 s |

\* Before the reboot the Mac was swapping (12 % free memory, load 5, parallel Rust build + Ollama);
those numbers are upper bounds, not typical. Post-reboot numbers are single runs.

- Batch of 5 files in one soffice call: 8.8 s (loaded). **Outputs with the same basename overwrite each other** (`sample.xlsx`/`sample.pptx` → one `sample.pdf`) — use a per-job outdir.
- **Same profile, 3 soffice in parallel: exit 0 for all, only 2/3 PDFs produced** (xlsx silently lost, empty log). Separate profiles (`-env:UserInstallation=file:///tmp/hearth-lo-N`): 3/3.
- A second `soffice --convert-to` with the profile of an already running headless instance is handed over to it via IPC: 1.1–2.2 s per file instead of ~7–11 s (loaded). The very first handed-over request hung for 274 s (machine was swapping); unreliable as a production mechanism.
- `qlmanage -t` on DOCX: produced nothing (2.7 s). `sips` PDF→PNG works (page 1 only, 0.35 s).
- XLSX → PDF uses print layout: the chart is cut across pages (see `out/xlsx/patched_lo-recalc-p1.png`). A preview needs a page setup (fit to width) or a range render.

### XLSX surgical patch (Rust)
- `sample_lo.xlsx`, edits B3=999.5, B10=`SUM(B2:B7)/6`, D4=`B4*2` (overwrites a formula): **17/19 entries identical** (CRC + compressed bytes, via `raw_copy_file`); changed only `xl/worksheets/sheet1.xml` and `xl/workbook.xml` (`fullCalcOnLoad="1"` appended to the existing `calcPr`). Patch takes ~2 ms.
- `sample.xlsx` (openpyxl, already has `fullCalcOnLoad`): 13/14 identical; `workbook.xml` is raw-copied when unchanged.
- Inside sheet1.xml only the edited `<c>` elements differ (streaming quick-xml, unchanged events re-emitted verbatim); cell style `s` is kept.
- **LibreOffice ignores `fullCalcOnLoad`** by default (`Calc/Formula/Load/OOXMLRecalcMode` = "never" for files with cached values): D3, totals and the cross-sheet `Справочник!F2` showed stale values (55, 870, 260). With `OOXMLRecalcMode=0` written into the dedicated profile's `registrymodifications.xcu` everything is correct: D3=924.5, B9=1739.5, D9=1464.5, B10=289.9167, F2=1999. Chart and conditional formatting survive and the chart shows the new value.
- calcChain dropping (when a formula cell is overwritten) is implemented but **not exercised**: neither openpyxl nor LibreOffice writes `calcChain.xml`. Needs a file saved by Excel.

### PPTX/DOCX via python sidecar
- PPTX: slide 3 shape «Итоги» `рост 12%` → `рост 17%` inside run 2: both runs keep bold/italic/size/colour (rendered check `out/sidecar/pptx-slide3-after.png`). Table cell (r3,c2) `?` → `150`. **57 parts identical, changed only `slide3.xml`, `slide5.xml`.**
- DOCX: paragraph text replaced, paragraph style kept (`Normal`, `Intense Quote`); mixed-format runs collapse to the first run's formatting (by design of the simple op). **17 parts identical, changed only `word/document.xml`.**
- Identity is checked on uncompressed content: Python `zipfile` recompresses every entry, so compressed bytes differ even for untouched parts.

### Read with locators
`out/units_xlsx.txt`, `out/units_pptx_docx.jsonl`. Samples:
```
## sample.xlsx › Sheet1 › summary  [A1:D10] 10x4, formulas=9
## sample.xlsx › Sheet1 › A2:D10
   | Месяц | Выручка | Расходы | Прибыль |
   | Янв | 120 | 70 |  [=B2-C2] |
{"loc": "sample.pptx › слайд 3 › фигура «Итоги»", "text": "Итог: рост 12%"}
{"loc": "sample.pptx › слайд 5 › таблица «Table 2»", "text": "Квартал | План | Факт\nQ1 | 100 | 95 ..."}
{"loc": "sample.docx › Отчёт Hearth › 2. Данные › 2.1 Таблица › таблица", "text": "Показатель | 2025 | 2026 ..."}
```
calamine returns cached values only: openpyxl files have empty `<v>` for formulas, so the value column is empty there (formula text is still available).

## Not done / open
- Long-lived LO instance over UNO (`unoserver`-style): LO's bundled Python is SIGKILLed on this Mac (likely code-signing / quarantine; not investigated).
- No Excel-authored test files (calcChain, shared formulas `<f t="shared">`, tables, pivots, `row spans`).
- New cells are not added to `<dimension ref>`; `row spans` are not updated (Excel tolerates both; unverified on Excel).
