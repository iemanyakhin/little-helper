//! Scenarios of the `office-read` spec (change add-office-read): every format read from a
//! generated fixture, locators checked against where the text was written.

use std::path::Path;
use std::time::Duration;

use lh_core::i18n::Lang;
use lh_office::fixtures::{self, Para, Slide, f, h, n, p, t};
use lh_office::{BlockKind, Error, Format, Limits, Locator, Selector, read, search};

fn tmp() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn find<'a>(doc: &'a lh_office::Document, needle: &str) -> &'a lh_office::Block {
    doc.blocks
        .iter()
        .find(|b| b.text.contains(needle))
        .unwrap_or_else(|| panic!("no block with {needle:?} in {:#?}", doc.blocks))
}

#[test]
fn spreadsheet_rows_with_cell_locators() {
    let d = tmp();
    let path = d.path().join("Бюджет.xlsx");
    fixtures::xlsx(
        &path,
        &[(
            "Лист1",
            vec![
                vec![t("Статья"), t("План"), t("Факт")],
                vec![t("Маркетинг"), n(400000.0), n(380000.0)],
                vec![
                    t("Итого"),
                    f("SUM(B2:B2)", Some(400000.0)),
                    f("SUM(C2:C2)", Some(380000.0)),
                ],
            ],
        )],
    )
    .unwrap();
    let doc = read(&path, &Limits::default()).unwrap();
    assert_eq!(doc.format, Format::Xlsx);
    let summary = &doc.blocks[0];
    assert_eq!(summary.kind, BlockKind::SheetSummary);
    assert!(summary.text.contains("A1:C3"), "{}", summary.text);
    assert!(summary.text.contains("formulas: 2"), "{}", summary.text);
    let total = find(&doc, "Итого");
    assert_eq!(
        total.locator,
        Locator::Cells {
            sheet: Some("Лист1".into()),
            range: "A3:C3".into()
        }
    );
    // cached value next to the formula, header as context
    assert!(
        total.text.contains("C3: 380000 (=SUM(C2:C2))"),
        "{}",
        total.text
    );
    assert_eq!(
        total.context.as_deref(),
        Some("A1: Статья | B1: План | C1: Факт")
    );
}

#[test]
fn formula_without_cached_value() {
    let d = tmp();
    let path = d.path().join("calc.xlsx");
    fixtures::xlsx(
        &path,
        &[("S", vec![vec![n(1.0), n(2.0), f("A1+B1", None)]])],
    )
    .unwrap();
    let doc = read(&path, &Limits::default()).unwrap();
    let row = doc
        .blocks
        .iter()
        .find(|b| b.kind == BlockKind::Row)
        .unwrap();
    assert!(row.text.contains("C1: =A1+B1"), "{}", row.text);
}

#[test]
fn search_cites_the_cell() {
    let d = tmp();
    fixtures::sample_project(d.path()).unwrap();
    let path = d.path().join("Бюджет.xlsx");
    let doc = read(&path, &Limits::default()).unwrap();
    let hits = search(&doc, "итоговый бюджет", 5);
    let first = &hits[0];
    assert_eq!(first.locator.cite(&path, Lang::Ru), "Бюджет.xlsx, Лист1!A4");
    // the value cell is cited when the query names the number
    let hits = search(&doc, "1234500", 5);
    assert_eq!(hits[0].locator.key(), "Лист1!C4");
}

#[test]
fn word_paragraphs_and_tables() {
    let d = tmp();
    let path = d.path().join("Отчёт.docx");
    fixtures::docx(
        &path,
        &[
            h(1, "1. Итоги"),
            p("Первый абзац."),
            h(1, "2. Данные"),
            p("Расходы на разработку превысили план."),
            Para::Table(vec![
                vec!["Показатель".into(), "Значение".into()],
                vec!["Выручка".into(), "5 400 000".into()],
            ]),
            p("После таблицы."),
        ],
    )
    .unwrap();
    let doc = read(&path, &Limits::default()).unwrap();
    let heading = find(&doc, "2. Данные");
    assert_eq!(heading.kind, BlockKind::Heading);
    let para = find(&doc, "Расходы");
    assert_eq!(
        para.locator,
        Locator::Paragraph {
            paragraph: 4,
            section: Some("2. Данные".into())
        }
    );
    assert_eq!(para.locator.label(Lang::Ru), "§ 2. Данные › абзац 4");
    let row = find(&doc, "Выручка");
    assert_eq!(
        row.locator,
        Locator::Table {
            table: 1,
            row: Some(2),
            section: Some("2. Данные".into())
        }
    );
    assert_eq!(row.text, "Выручка | 5 400 000");
    assert_eq!(row.context.as_deref(), Some("Показатель | Значение"));
    // table paragraphs do not shift the body numbering
    let after = find(&doc, "После таблицы");
    assert!(matches!(
        after.locator,
        Locator::Paragraph { paragraph: 5, .. }
    ));
}

#[test]
fn slides_shapes_tables_and_notes() {
    let d = tmp();
    let path = d.path().join("Встреча.pptx");
    fixtures::pptx(
        &path,
        &[
            Slide {
                title: "Вступление".into(),
                body: vec!["Повестка".into()],
                ..Default::default()
            },
            Slide {
                title: "Тарифы".into(),
                body: vec!["Тариф для Альфы".into()],
                table: Some(vec![
                    vec!["Клиент".into(), "Тариф".into()],
                    vec!["Альфа".into(), "Бизнес".into()],
                ]),
                notes: Some("Обсудить скидку".into()),
            },
        ],
    )
    .unwrap();
    let doc = read(&path, &Limits::default()).unwrap();
    let body = find(&doc, "Тариф для Альфы");
    assert_eq!(
        body.locator,
        Locator::Slide {
            slide: 2,
            shape: Some("Содержимое".into())
        }
    );
    assert_eq!(body.context.as_deref(), Some("Тарифы"));
    assert_eq!(body.locator.label(Lang::Ru), "слайд 2 › «Содержимое»");
    let table = find(&doc, "Альфа | Бизнес");
    assert_eq!(table.kind, BlockKind::Table);
    let notes = find(&doc, "скидку");
    assert_eq!(notes.locator, Locator::Notes { slide: 2 });
    // slide numbers are not content
    assert!(
        !doc.blocks.iter().any(|b| b.text.trim() == "2"),
        "{:#?}",
        doc.blocks
    );
}

#[test]
fn pdf_text_per_page() {
    let d = tmp();
    let path = d.path().join("c.pdf");
    fixtures::pdf(
        &path,
        &["Service agreement", "The total budget is 1234500 RUB"],
    )
    .unwrap();
    let doc = read(&path, &Limits::default()).unwrap();
    let b = find(&doc, "1234500");
    assert_eq!(b.locator, Locator::Page { page: 2 });
    assert_eq!(b.locator.cite(&path, Lang::Ru), "c.pdf, стр. 2");
    assert!(find(&doc, "agreement").locator == Locator::Page { page: 1 });
}

#[test]
fn csv_markdown_and_text() {
    let d = tmp();
    let csv = d.path().join("Продажи.csv");
    std::fs::write(&csv, "Месяц;Выручка\nОктябрь;1800000\nНоябрь;1750000\n").unwrap();
    let doc = read(&csv, &Limits::default()).unwrap();
    let row = find(&doc, "Ноябрь");
    assert_eq!(row.locator.key(), "A3:B3");
    assert_eq!(row.text, "A3: Ноябрь | B3: 1750000");

    let md = d.path().join("notes.md");
    std::fs::write(
        &md,
        "# Совещание\n\nПервый абзац\nвторая строка\n\n## Решения\n\nУтвердить смету.\n",
    )
    .unwrap();
    let doc = read(&md, &Limits::default()).unwrap();
    let para = find(&doc, "Утвердить");
    assert_eq!(para.locator, Locator::Lines { start: 8, end: 8 });
    assert_eq!(para.context.as_deref(), Some("Решения"));
    assert_eq!(find(&doc, "Первый").locator.key(), "lines 3-4");

    let txt = d.path().join("cp1251.txt");
    let (bytes, _, _) = encoding_rs::WINDOWS_1251.encode("Привет, мир");
    std::fs::write(&txt, bytes).unwrap();
    assert_eq!(
        read(&txt, &Limits::default()).unwrap().blocks[0].text,
        "Привет, мир"
    );
}

#[test]
fn size_and_character_limits() {
    let d = tmp();
    let path = d.path().join("big.txt");
    std::fs::write(&path, "слово\n\n".repeat(1000)).unwrap();
    let e = read(
        &path,
        &Limits {
            max_bytes: 100,
            ..Default::default()
        },
    )
    .unwrap_err();
    assert!(matches!(e, Error::TooLarge { .. }), "{e}");
    let doc = read(
        &path,
        &Limits {
            max_chars: 50,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(doc.blocks.len(), 10);
    assert!(doc.truncated.is_some());
}

#[test]
fn unsupported_and_broken_files() {
    let d = tmp();
    let exe = d.path().join("a.exe");
    std::fs::write(&exe, "x").unwrap();
    assert!(matches!(
        read(&exe, &Limits::default()),
        Err(Error::Unsupported(_))
    ));
    let bad = d.path().join("bad.docx");
    std::fs::write(&bad, "not a zip").unwrap();
    assert!(read(&bad, &Limits::default()).is_err());
    let bad = d.path().join("bad.pdf");
    std::fs::write(&bad, "%PDF-1.4 garbage").unwrap();
    assert!(
        read(&bad, &Limits::default())
            .map(|d| d.blocks.is_empty())
            .unwrap_or(true)
    );
}

#[test]
fn read_respects_the_time_budget() {
    let d = tmp();
    let path = d.path().join("t.md");
    std::fs::write(&path, "# a\n\ntext\n").unwrap();
    let doc = read(
        &path,
        &Limits {
            timeout: Duration::from_secs(5),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(doc.blocks.len(), 2);
}

#[test]
fn selector_picks_blocks() {
    let d = tmp();
    fixtures::sample_project(d.path()).unwrap();
    let doc = read(&d.path().join("Бюджет.xlsx"), &Limits::default()).unwrap();
    let sel = Selector::parse("Лист1!A4:C4");
    let picked: Vec<_> = doc.blocks.iter().filter(|b| sel.matches(b)).collect();
    assert_eq!(picked.len(), 2, "{picked:#?}"); // the sheet summary and row 4
    assert!(picked[1].text.contains("Итоговый бюджет"));
    let doc = read(&d.path().join("Встреча.pptx"), &Limits::default()).unwrap();
    let sel = Selector::parse("slide 2");
    assert!(
        doc.blocks
            .iter()
            .filter(|b| sel.matches(b))
            .all(|b| b.unit == "slide:2")
    );
    let _ = Path::new("");
}

/// A picture with `text` (and, for `.pdf`, a two-page PDF of that picture without a text
/// layer, like a scan), drawn by AppKit through `osascript` on macOS or ImageMagick elsewhere.
/// `false` when neither can draw here.
fn draw_scan(out: &std::path::Path, text: &str) -> bool {
    if cfg!(target_os = "macos") {
        const JS: &str = r#"
ObjC.import('AppKit'); ObjC.import('PDFKit');
function run(argv) {
  const out = argv[0], text = argv[1];
  const img = $.NSImage.alloc.initWithSize($.NSMakeSize(1200, 300));
  img.lockFocus;
  $.NSColor.whiteColor.setFill; $.NSRectFill($.NSMakeRect(0, 0, 1200, 300));
  const attrs = $.NSDictionary.dictionaryWithObjectsForKeys(
    $([$.NSFont.systemFontOfSize(56), $.NSColor.blackColor]),
    $([$.NSFontAttributeName, $.NSForegroundColorAttributeName]));
  $(text).drawAtPointWithAttributes($.NSMakePoint(40, 110), attrs);
  img.unlockFocus;
  if (out.endsWith('.pdf')) {
    const doc = $.PDFDocument.alloc.init;
    doc.insertPageAtIndex($.PDFPage.alloc.initWithImage(img), 0);
    doc.insertPageAtIndex($.PDFPage.alloc.initWithImage(img), 1);
    doc.writeToFile(out);
  } else {
    const rep = $.NSBitmapImageRep.imageRepWithData(img.TIFFRepresentation);
    rep.representationUsingTypeProperties($.NSBitmapImageFileTypePNG, $({})).writeToFileAtomically(out, true);
  }
}
"#;
        let script = out.with_extension("js");
        std::fs::write(&script, JS).unwrap();
        return std::process::Command::new("/usr/bin/osascript")
            .args(["-l", "JavaScript"])
            .arg(&script)
            .arg(out)
            .arg(text)
            .status()
            .is_ok_and(|s| s.success())
            && out.exists();
    }
    let Some(convert) = lh_office::ocr::find_tool("convert") else {
        return false;
    };
    std::process::Command::new(convert)
        .args([
            "-size",
            "1200x300",
            "xc:white",
            "-fill",
            "black",
            "-pointsize",
            "56",
        ])
        .args(["-annotate", "+40+170", text])
        .arg(out)
        .status()
        .is_ok_and(|s| s.success())
        && out.exists()
}

/// office-read "Scanned pages and images are read through OCR": a picture becomes one block
/// at «стр. 1 (OCR)» and the pages of a scanned PDF get «стр. N (OCR)». Skipped when this
/// machine has no OCR engine or cannot draw the test picture.
#[test]
fn ocr_reads_images_and_scanned_pdfs() {
    let Some(engine) = lh_office::ocr::engine() else {
        eprintln!(
            "SKIPPED: no OCR engine ({})",
            lh_office::ocr::no_engine_hint()
        );
        return;
    };
    let d = tmp();
    let png = d.path().join("скан.png");
    if !draw_scan(&png, "Invoice 4217 total") {
        eprintln!("SKIPPED: cannot draw a test picture here");
        return;
    }
    let doc = read(&png, &Limits::default()).unwrap();
    assert_eq!(doc.format, lh_office::Format::Image);
    let b = find(&doc, "4217");
    assert_eq!(b.locator, Locator::OcrPage { page: 1 });
    assert_eq!(b.locator.cite(&png, Lang::Ru), "скан.png, стр. 1 (OCR)");
    assert!(
        doc.warnings.iter().any(|w| w.contains("OCR")),
        "{:?}",
        doc.warnings
    );
    if !engine.reads_pdf() {
        return;
    }
    let pdf = d.path().join("scan.pdf");
    if cfg!(target_os = "macos") {
        assert!(draw_scan(&pdf, "Invoice 4217 total"));
    } else if lh_office::ocr::find_tool("convert").is_none()
        || !std::process::Command::new("convert")
            .arg(&png)
            .arg(&png)
            .arg(&pdf)
            .status()
            .is_ok_and(|s| s.success())
    {
        return;
    }
    let doc = read(&pdf, &Limits::default()).unwrap();
    let pages: Vec<&Locator> = doc
        .blocks
        .iter()
        .filter(|b| b.text.contains("4217"))
        .map(|b| &b.locator)
        .collect();
    assert_eq!(
        pages,
        [&Locator::OcrPage { page: 1 }, &Locator::OcrPage { page: 2 }],
        "{:#?}",
        doc.blocks
    );
    assert_eq!(pages[1].label(Lang::Ru), "стр. 2 (OCR)");
}

/// Pictures are their own format (kind `image`); the hint for a machine without an OCR engine
/// names what to install.
#[test]
fn image_format_and_no_engine_hint() {
    let msg = lh_office::ocr::no_engine_hint();
    assert!(
        msg.contains("tesseract") && msg.contains("osascript"),
        "{msg}"
    );
    assert_eq!(
        lh_office::Format::from_path(std::path::Path::new("a.JPG")),
        Some(lh_office::Format::Image)
    );
    assert_eq!(lh_office::Format::Image.kind(), "image");
}
