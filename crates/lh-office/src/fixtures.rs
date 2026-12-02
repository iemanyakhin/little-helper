//! Small generated documents of every format (feature `fixtures`): tests of lh-office,
//! lh-index and lhd, benchmarks and live checks build their files here instead of keeping
//! binary blobs in git. The packages are minimal (only the parts readers need): they are
//! read by this crate, calamine and poppler, not meant for Office.

use std::io::Write;
use std::path::Path;

use zip::write::SimpleFileOptions;

/// A spreadsheet cell.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Empty,
    Text(String),
    Number(f64),
    /// A formula (without `=`) with its cached value, or none (as openpyxl writes).
    Formula(String, Option<f64>),
}

pub fn t(s: &str) -> Cell {
    Cell::Text(s.to_string())
}

pub fn n(v: f64) -> Cell {
    Cell::Number(v)
}

pub fn f(formula: &str, cached: Option<f64>) -> Cell {
    Cell::Formula(formula.to_string(), cached)
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn write_zip(path: &Path, parts: &[(String, String)]) -> std::io::Result<()> {
    let file = std::fs::File::create(path)?;
    let mut z = zip::ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, body) in parts {
        z.start_file(name.as_str(), opts)
            .map_err(std::io::Error::other)?;
        z.write_all(body.as_bytes())?;
    }
    z.finish().map_err(std::io::Error::other)?;
    Ok(())
}

const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;

/// An XLSX workbook: sheets of rows (row 1 first, column A first). Strings are inline.
pub fn xlsx(path: &Path, sheets: &[(&str, Vec<Vec<Cell>>)]) -> std::io::Result<()> {
    let mut parts = vec![
        (
            "[Content_Types].xml".to_string(),
            format!(
                r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>{}</Types>"#,
                (1..=sheets.len())
                    .map(|i| format!(r#"<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#))
                    .collect::<String>()
            ),
        ),
        (
            "_rels/.rels".to_string(),
            format!(
                r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#
            ),
        ),
        (
            "xl/workbook.xml".to_string(),
            format!(
                r#"{XML}<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>{}</sheets></workbook>"#,
                sheets
                    .iter()
                    .enumerate()
                    .map(|(i, (name, _))| format!(
                        r#"<sheet name="{}" sheetId="{}" r:id="rId{}"/>"#,
                        esc(name),
                        i + 1,
                        i + 1
                    ))
                    .collect::<String>()
            ),
        ),
        (
            "xl/_rels/workbook.xml.rels".to_string(),
            format!(
                r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{}</Relationships>"#,
                (1..=sheets.len())
                    .map(|i| format!(r#"<Relationship Id="rId{i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{i}.xml"/>"#))
                    .collect::<String>()
            ),
        ),
    ];
    for (i, (_, rows)) in sheets.iter().enumerate() {
        let mut data = String::new();
        for (r, row) in rows.iter().enumerate() {
            data.push_str(&format!(r#"<row r="{}">"#, r + 1));
            for (c, cell) in row.iter().enumerate() {
                let addr = crate::cell_name(r as u32, c as u32);
                match cell {
                    Cell::Empty => {}
                    Cell::Text(s) => data.push_str(&format!(
                        r#"<c r="{addr}" t="inlineStr"><is><t>{}</t></is></c>"#,
                        esc(s)
                    )),
                    Cell::Number(v) => data.push_str(&format!(r#"<c r="{addr}"><v>{v}</v></c>"#)),
                    Cell::Formula(fm, Some(v)) => data.push_str(&format!(
                        r#"<c r="{addr}"><f>{}</f><v>{v}</v></c>"#,
                        esc(fm)
                    )),
                    Cell::Formula(fm, None) => {
                        data.push_str(&format!(r#"<c r="{addr}"><f>{}</f></c>"#, esc(fm)))
                    }
                }
            }
            data.push_str("</row>");
        }
        parts.push((
            format!("xl/worksheets/sheet{}.xml", i + 1),
            format!(
                r#"{XML}<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{data}</sheetData></worksheet>"#
            ),
        ));
    }
    write_zip(path, &parts)
}

/// A piece of a Word document.
#[derive(Debug, Clone, PartialEq)]
pub enum Para {
    /// Heading of level 1–3.
    Heading(u8, String),
    Text(String),
    Table(Vec<Vec<String>>),
}

pub fn h(level: u8, s: &str) -> Para {
    Para::Heading(level, s.to_string())
}

pub fn p(s: &str) -> Para {
    Para::Text(s.to_string())
}

fn w_p(text: &str, style: Option<&str>) -> String {
    let ppr = style
        .map(|s| format!(r#"<w:pPr><w:pStyle w:val="{s}"/></w:pPr>"#))
        .unwrap_or_default();
    format!(
        r#"<w:p>{ppr}<w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#,
        esc(text)
    )
}

/// A DOCX document with `Heading1..3` styles named `heading N`.
pub fn docx(path: &Path, body: &[Para]) -> std::io::Result<()> {
    let mut xml = String::new();
    for para in body {
        match para {
            Para::Heading(l, s) => xml.push_str(&w_p(s, Some(&format!("Heading{l}")))),
            Para::Text(s) => xml.push_str(&w_p(s, None)),
            Para::Table(rows) => {
                xml.push_str("<w:tbl>");
                for row in rows {
                    xml.push_str("<w:tr>");
                    for cell in row {
                        xml.push_str(&format!("<w:tc>{}</w:tc>", w_p(cell, None)));
                    }
                    xml.push_str("</w:tr>");
                }
                xml.push_str("</w:tbl>");
            }
        }
    }
    let styles: String = (1..=3)
        .map(|l| format!(r#"<w:style w:type="paragraph" w:styleId="Heading{l}"><w:name w:val="heading {l}"/></w:style>"#))
        .collect();
    write_zip(
        path,
        &[
            (
                "[Content_Types].xml".into(),
                format!(
                    r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#
                ),
            ),
            (
                "_rels/.rels".into(),
                format!(
                    r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#
                ),
            ),
            (
                "word/_rels/document.xml.rels".into(),
                format!(
                    r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#
                ),
            ),
            (
                "word/styles.xml".into(),
                format!(
                    r#"{XML}<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{styles}</w:styles>"#
                ),
            ),
            (
                "word/document.xml".into(),
                format!(
                    r#"{XML}<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{xml}</w:body></w:document>"#
                ),
            ),
        ],
    )
}

/// One slide of [`pptx`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Slide {
    pub title: String,
    /// Paragraphs of the body shape («Содержимое»).
    pub body: Vec<String>,
    pub table: Option<Vec<Vec<String>>>,
    pub notes: Option<String>,
}

const NS_PML: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;

fn a_paras(paras: &[String]) -> String {
    paras
        .iter()
        .map(|s| format!(r#"<a:p><a:r><a:t>{}</a:t></a:r></a:p>"#, esc(s)))
        .collect()
}

fn sp(id: u32, name: &str, ph: Option<&str>, paras: &[String]) -> String {
    let ph = ph
        .map(|t| format!(r#"<p:nvPr><p:ph type="{t}"/></p:nvPr>"#))
        .unwrap_or_else(|| "<p:nvPr/>".into());
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{}"/><p:cNvSpPr/>{ph}</p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/>{}</p:txBody></p:sp>"#,
        esc(name),
        a_paras(paras)
    )
}

/// A PPTX presentation: per slide a title, a body, an optional table and notes.
pub fn pptx(path: &Path, slides: &[Slide]) -> std::io::Result<()> {
    let mut parts: Vec<(String, String)> = vec![];
    let mut types = String::new();
    let mut pres_rels = String::new();
    let mut ids = String::new();
    for (i, s) in slides.iter().enumerate() {
        let n = i + 1;
        let mut tree = sp(
            2,
            "Заголовок 1",
            Some("title"),
            std::slice::from_ref(&s.title),
        );
        if !s.body.is_empty() {
            tree.push_str(&sp(3, "Содержимое", None, &s.body));
        }
        if let Some(rows) = &s.table {
            let rows_xml: String = rows
                .iter()
                .map(|r| {
                    format!(
                        "<a:tr>{}</a:tr>",
                        r.iter()
                            .map(|c| format!(
                                "<a:tc><a:txBody><a:bodyPr/>{}</a:txBody></a:tc>",
                                a_paras(std::slice::from_ref(c))
                            ))
                            .collect::<String>()
                    )
                })
                .collect();
            tree.push_str(&format!(
                r#"<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="4" name="Таблица 1"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><a:graphic><a:graphicData><a:tbl>{rows_xml}</a:tbl></a:graphicData></a:graphic></p:graphicFrame>"#
            ));
        }
        tree.push_str(&sp(9, "Номер слайда", Some("sldNum"), &[n.to_string()]));
        parts.push((
            format!("ppt/slides/slide{n}.xml"),
            format!(r#"{XML}<p:sld {NS_PML}><p:cSld><p:spTree>{tree}</p:spTree></p:cSld></p:sld>"#),
        ));
        types.push_str(&format!(r#"<Override PartName="/ppt/slides/slide{n}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/>"#));
        pres_rels.push_str(&format!(r#"<Relationship Id="rId{n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="slides/slide{n}.xml"/>"#));
        ids.push_str(&format!(r#"<p:sldId id="{}" r:id="rId{n}"/>"#, 255 + n));
        if let Some(notes) = &s.notes {
            parts.push((
                format!("ppt/slides/_rels/slide{n}.xml.rels"),
                format!(r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide" Target="../notesSlides/notesSlide{n}.xml"/></Relationships>"#),
            ));
            let tree = format!(
                "{}{}",
                sp(2, "Изображение слайда", Some("sldImg"), &[]),
                sp(3, "Заметки", Some("body"), std::slice::from_ref(notes))
            );
            parts.push((
                format!("ppt/notesSlides/notesSlide{n}.xml"),
                format!(r#"{XML}<p:notes {NS_PML}><p:cSld><p:spTree>{tree}</p:spTree></p:cSld></p:notes>"#),
            ));
            types.push_str(&format!(r#"<Override PartName="/ppt/notesSlides/notesSlide{n}.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml"/>"#));
        }
    }
    parts.push((
        "ppt/presentation.xml".into(),
        format!(r#"{XML}<p:presentation {NS_PML}><p:sldIdLst>{ids}</p:sldIdLst></p:presentation>"#),
    ));
    parts.push((
        "ppt/_rels/presentation.xml.rels".into(),
        format!(r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{pres_rels}</Relationships>"#),
    ));
    parts.push((
        "_rels/.rels".into(),
        format!(r#"{XML}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/></Relationships>"#),
    ));
    parts.push((
        "[Content_Types].xml".into(),
        format!(r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>{types}</Types>"#),
    ));
    write_zip(path, &parts)
}

/// A PDF with one page per entry; each line of a page is one line of Helvetica text.
/// Latin-1 text only (the standard font has no Cyrillic).
pub fn pdf(path: &Path, pages: &[&str]) -> std::io::Result<()> {
    let mut objs: Vec<String> = Vec::new();
    // 1 catalog, 2 pages, 3 font, then (page, content) pairs
    let kids: String = (0..pages.len())
        .map(|i| format!("{} 0 R ", 4 + 2 * i))
        .collect();
    objs.push("<< /Type /Catalog /Pages 2 0 R >>".into());
    objs.push(format!(
        "<< /Type /Pages /Kids [{kids}] /Count {} >>",
        pages.len()
    ));
    objs.push(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    );
    for (i, text) in pages.iter().enumerate() {
        let mut stream = String::from("BT /F1 12 Tf 14 TL 72 720 Td\n");
        for line in text.lines() {
            let l = line
                .replace('\\', "\\\\")
                .replace('(', "\\(")
                .replace(')', "\\)");
            stream.push_str(&format!("({l}) Tj T*\n"));
        }
        stream.push_str("ET");
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            5 + 2 * i
        ));
        objs.push(format!(
            "<< /Length {} >>\nstream\n{stream}\nendstream",
            stream.len()
        ));
    }
    let mut out = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.push_str(&format!("{} 0 obj\n{o}\nendobj\n", i + 1));
    }
    let xref = out.len();
    out.push_str(&format!(
        "xref\n0 {}\n0000000000 65535 f \n",
        objs.len() + 1
    ));
    for off in offsets {
        out.push_str(&format!("{off:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objs.len() + 1
    ));
    std::fs::write(path, out)
}

/// The scenario-8 project: a budget workbook, a report, a presentation, a PDF, a CSV and
/// notes, under `dir`. Returns the file names.
pub fn sample_project(dir: &Path) -> std::io::Result<Vec<String>> {
    std::fs::create_dir_all(dir)?;
    xlsx(
        &dir.join("Бюджет.xlsx"),
        &[
            (
                "Лист1",
                vec![
                    vec![t("Статья"), t("План"), t("Факт")],
                    vec![t("Маркетинг"), n(400000.0), n(380000.0)],
                    vec![t("Разработка"), n(800000.0), n(854500.0)],
                    vec![
                        t("Итоговый бюджет"),
                        f("SUM(B2:B3)", Some(1200000.0)),
                        f("SUM(C2:C3)", Some(1234500.0)),
                    ],
                ],
            ),
            (
                "Справочник",
                vec![vec![t("Курс"), n(92.5)], vec![t("Квартал"), t("Q4")]],
            ),
        ],
    )?;
    docx(
        &dir.join("Отчёт.docx"),
        &[
            h(1, "1. Итоги квартала"),
            p("Выручка за четвёртый квартал выросла на 12 процентов."),
            h(1, "2. Данные"),
            p("Расходы на разработку превысили план."),
            Para::Table(vec![
                vec!["Показатель".into(), "Значение".into()],
                vec!["Выручка".into(), "5 400 000".into()],
            ]),
        ],
    )?;
    pptx(
        &dir.join("Встреча.pptx"),
        &[
            Slide {
                title: "Продажи Q4".into(),
                body: vec!["План выполнен на 103 процента".into()],
                ..Default::default()
            },
            Slide {
                title: "Тарифы".into(),
                body: vec!["Тариф для Альфы: 1 500 в месяц".into()],
                table: Some(vec![
                    vec!["Клиент".into(), "Тариф".into()],
                    vec!["Альфа".into(), "Бизнес".into()],
                ]),
                notes: Some("Обсудить скидку для Альфы".into()),
            },
        ],
    )?;
    pdf(
        &dir.join("Contract.pdf"),
        &[
            "Service agreement\nParties: Alpha LLC and Beta LLC",
            "Payment terms\nThe total budget is 1234500 RUB per quarter",
        ],
    )?;
    std::fs::write(
        dir.join("Продажи.csv"),
        "Месяц;Выручка\nОктябрь;1800000\nНоябрь;1750000\nДекабрь;1850000\n",
    )?;
    std::fs::write(
        dir.join("Заметки.md"),
        "# Совещание\n\nОбсудили итоговый бюджет на Q4 и сроки.\n\n## Решения\n\nУтвердить смету до пятницы.\n",
    )?;
    Ok(vec![
        "Бюджет.xlsx".into(),
        "Отчёт.docx".into(),
        "Встреча.pptx".into(),
        "Contract.pdf".into(),
        "Продажи.csv".into(),
        "Заметки.md".into(),
    ])
}
