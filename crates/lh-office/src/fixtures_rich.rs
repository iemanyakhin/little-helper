//! Office files with the formatting edits must keep (feature `fixtures`): styles and number
//! formats, shared strings, merged cells, conditional formatting, data validation, a
//! cross-sheet formula, a calculation chain, a theme and document properties (XLSX); headings,
//! runs with mixed formatting, a table, a section break, a header (DOCX); a title, runs, a
//! table, a layout and a master (PPTX). Parts are close to what Office writes.

use std::io::Write;
use std::path::Path;

use zip::write::SimpleFileOptions;

const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const NS_MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const NS_R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const PKG_REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";

fn zip(path: &Path, parts: &[(&str, String)]) -> std::io::Result<()> {
    let mut z = zip::ZipWriter::new(std::fs::File::create(path)?);
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, body) in parts {
        z.start_file(*name, opts).map_err(std::io::Error::other)?;
        z.write_all(body.as_bytes())?;
    }
    z.finish().map_err(std::io::Error::other)?;
    Ok(())
}

fn props() -> String {
    format!(
        r#"{XML}<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:creator>Little Helper</dc:creator><dc:title>Бюджет</dc:title></cp:coreProperties>"#
    )
}

/// Budget workbook: sheet «Бюджет» (header A1:C1 merged title row 1, header row 2, items rows
/// 3–6 with styles and a currency number format, total row 7 `=SUM(C3:C6)`, conditional
/// formatting C3:C6, data validation B3:B6) and sheet «Итоги» with `=Бюджет!C7*2`.
pub fn xlsx_budget(path: &Path) -> std::io::Result<()> {
    let ct = format!(
        r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/worksheets/sheet2.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/><Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/><Override PartName="/xl/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/><Override PartName="/xl/calcChain.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.calcChain+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#
    );
    let rels = format!(
        r#"{XML}<Relationships xmlns="{PKG_REL}"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="xl/workbook.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#
    );
    let wb = format!(
        r#"{XML}<workbook xmlns="{NS_MAIN}" xmlns:r="{NS_R}"><workbookPr/><bookViews><workbookView activeTab="0"/></bookViews><sheets><sheet name="Бюджет" sheetId="1" r:id="rId1"/><sheet name="Итоги" sheetId="2" r:id="rId2"/></sheets><definedNames><definedName name="Итого">Бюджет!$C$7</definedName></definedNames><calcPr calcId="191029"/></workbook>"#
    );
    let wb_rels = format!(
        r#"{XML}<Relationships xmlns="{PKG_REL}"><Relationship Id="rId1" Type="{REL}/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="{REL}/worksheet" Target="worksheets/sheet2.xml"/><Relationship Id="rId3" Type="{REL}/styles" Target="styles.xml"/><Relationship Id="rId4" Type="{REL}/sharedStrings" Target="sharedStrings.xml"/><Relationship Id="rId5" Type="{REL}/theme" Target="theme/theme1.xml"/><Relationship Id="rId6" Type="{REL}/calcChain" Target="calcChain.xml"/></Relationships>"#
    );
    let styles = format!(
        r##"{XML}<styleSheet xmlns="{NS_MAIN}"><numFmts count="1"><numFmt numFmtId="164" formatCode="#,##0.00\ &quot;₽&quot;"/></numFmts><fonts count="2"><font><sz val="11"/><name val="Calibri"/></font><font><b/><sz val="11"/><name val="Calibri"/></font></fonts><fills count="2"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill></fills><borders count="1"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="3"><xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/><xf numFmtId="0" fontId="1" fillId="0" borderId="0" xfId="0" applyFont="1"/><xf numFmtId="164" fontId="0" fillId="0" borderId="0" xfId="0" applyNumberFormat="1"/></cellXfs><dxfs count="1"><dxf><font><color rgb="FF9C0006"/></font></dxf></dxfs></styleSheet>"##
    );
    // shared strings: 0 title, 1 Статья, 2 Категория, 3 Сумма, 4 Аренда, 5 Связь, 6 Еда, 7 Транспорт, 8 Итого, 9 Офис, 10 Дом
    let ss_items = [
        "Бюджет на декабрь",
        "Статья",
        "Категория",
        "Сумма",
        "Аренда",
        "Связь",
        "Еда",
        "Транспорт",
        "Итого",
        "Офис",
        "Дом",
    ];
    let ss = format!(
        r#"{XML}<sst xmlns="{NS_MAIN}" count="{n}" uniqueCount="{n}">{}</sst>"#,
        ss_items
            .iter()
            .map(|s| format!("<si><t>{s}</t></si>"))
            .collect::<String>(),
        n = ss_items.len()
    );
    let row = |r: u32, a: &str, b: &str, c: f64| {
        format!(
            r#"<row r="{r}" spans="1:3"><c r="A{r}" t="s"><v>{a}</v></c><c r="B{r}" t="s"><v>{b}</v></c><c r="C{r}" s="2"><v>{c}</v></c></row>"#
        )
    };
    let sheet1 = format!(
        r#"{XML}<worksheet xmlns="{NS_MAIN}" xmlns:r="{NS_R}"><dimension ref="A1:C7"/><sheetViews><sheetView workbookViewId="0"/></sheetViews><sheetFormatPr defaultRowHeight="15"/><cols><col min="1" max="1" width="24" customWidth="1"/></cols><sheetData><row r="1" spans="1:3"><c r="A1" s="1" t="s"><v>0</v></c></row><row r="2" spans="1:3"><c r="A2" s="1" t="s"><v>1</v></c><c r="B2" s="1" t="s"><v>2</v></c><c r="C2" s="1" t="s"><v>3</v></c></row>{}{}{}{}<row r="7" spans="1:3"><c r="A7" s="1" t="s"><v>8</v></c><c r="C7" s="2"><f>SUM(C3:C6)</f><v>91500</v></c></row></sheetData><mergeCells count="1"><mergeCell ref="A1:C1"/></mergeCells><conditionalFormatting sqref="C3:C6"><cfRule type="cellIs" dxfId="0" priority="1" operator="greaterThan"><formula>$C$7/2</formula></cfRule></conditionalFormatting><dataValidations count="1"><dataValidation type="list" allowBlank="1" sqref="B3:B6"><formula1>"Офис,Дом"</formula1></dataValidation></dataValidations><pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" footer="0.3"/></worksheet>"#,
        row(3, "4", "10", 60000.0),
        row(4, "5", "9", 1500.0),
        row(5, "6", "10", 25000.0),
        row(6, "7", "10", 5000.0),
    );
    let sheet2 = format!(
        r#"{XML}<worksheet xmlns="{NS_MAIN}"><dimension ref="A1:B1"/><sheetData><row r="1"><c r="A1" t="inlineStr"><is><t>Вдвое</t></is></c><c r="B1"><f>Бюджет!C7*2</f><v>183000</v></c></row></sheetData></worksheet>"#
    );
    let theme = format!(
        r#"{XML}<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="Office"><a:themeElements><a:clrScheme name="Office"><a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1></a:clrScheme></a:themeElements></a:theme>"#
    );
    let calc = format!(
        r#"{XML}<calcChain xmlns="{NS_MAIN}"><c r="C7" i="1"/><c r="B1" i="2"/></calcChain>"#
    );
    zip(
        path,
        &[
            ("[Content_Types].xml", ct),
            ("_rels/.rels", rels),
            ("docProps/core.xml", props()),
            ("xl/workbook.xml", wb),
            ("xl/_rels/workbook.xml.rels", wb_rels),
            ("xl/styles.xml", styles),
            ("xl/sharedStrings.xml", ss),
            ("xl/theme/theme1.xml", theme),
            ("xl/worksheets/sheet1.xml", sheet1),
            ("xl/worksheets/sheet2.xml", sheet2),
            ("xl/calcChain.xml", calc),
        ],
    )
}

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

/// Report: heading «1. Итоги» (Heading1), a paragraph whose words are in three runs (plain,
/// bold, italic), heading «2. Данные», a 3×2 table, a closing paragraph, a section break, and
/// a header part.
pub fn docx_report(path: &Path) -> std::io::Result<()> {
    let ct = format!(
        r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/><Override PartName="/word/header1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.header+xml"/><Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/></Types>"#
    );
    let rels = format!(
        r#"{XML}<Relationships xmlns="{PKG_REL}"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="word/document.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/></Relationships>"#
    );
    let doc_rels = format!(
        r#"{XML}<Relationships xmlns="{PKG_REL}"><Relationship Id="rId1" Type="{REL}/styles" Target="styles.xml"/><Relationship Id="rId2" Type="{REL}/header" Target="header1.xml"/></Relationships>"#
    );
    let styles = format!(
        r#"{XML}<w:styles xmlns:w="{W}"><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/><w:pPr><w:outlineLvl w:val="0"/></w:pPr><w:rPr><w:b/><w:sz w:val="32"/></w:rPr></w:style><w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/></w:style></w:styles>"#
    );
    let cell = |t: &str| {
        format!(
            r#"<w:tc><w:tcPr><w:tcW w:w="4500" w:type="dxa"/></w:tcPr><w:p><w:r><w:rPr><w:sz w:val="20"/></w:rPr><w:t>{t}</w:t></w:r></w:p></w:tc>"#
        )
    };
    let tr = |a: &str, b: &str| format!("<w:tr>{}{}</w:tr>", cell(a), cell(b));
    let doc = format!(
        r#"{XML}<w:document xmlns:w="{W}" xmlns:r="{NS_R}"><w:body><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>1. Итоги</w:t></w:r></w:p><w:p><w:pPr><w:jc w:val="both"/></w:pPr><w:r><w:t xml:space="preserve">Выручка за ноябрь </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>выросла на 12%</w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t xml:space="preserve"> к октябрю.</w:t></w:r></w:p><w:p/><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>2. Данные</w:t></w:r></w:p><w:tbl><w:tblPr><w:tblStyle w:val="TableGrid"/><w:tblW w:w="9000" w:type="dxa"/></w:tblPr><w:tblGrid><w:gridCol w:w="4500"/><w:gridCol w:w="4500"/></w:tblGrid>{}{}{}</w:tbl><w:p><w:pPr><w:pStyle w:val="Quote"/></w:pPr><w:r><w:rPr><w:color w:val="2F5496"/></w:rPr><w:t>Подготовлено автоматически.</w:t></w:r></w:p><w:sectPr><w:headerReference w:type="default" r:id="rId2"/><w:pgSz w:w="11906" w:h="16838"/></w:sectPr></w:body></w:document>"#,
        tr("Показатель", "Значение"),
        tr("Выручка", "5 400 000"),
        tr("Расходы", "3 100 000"),
    );
    let header = format!(
        r#"{XML}<w:hdr xmlns:w="{W}"><w:p><w:r><w:t>ООО «Ромашка» — конфиденциально</w:t></w:r></w:p></w:hdr>"#
    );
    zip(
        path,
        &[
            ("[Content_Types].xml", ct),
            ("_rels/.rels", rels),
            ("docProps/core.xml", props()),
            ("word/document.xml", doc),
            ("word/_rels/document.xml.rels", doc_rels),
            ("word/styles.xml", styles),
            ("word/header1.xml", header),
        ],
    )
}

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";

/// Deck: slide 1 «Итоги квартала» with a body shape «Содержимое» whose text is split in a bold
/// and a plain run; slide 2 «Тарифы» with a 2×2 table «Таблица 1»; a layout and a master.
pub fn pptx_deck(path: &Path) -> std::io::Result<()> {
    let ct = format!(
        r#"{XML}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/><Override PartName="/ppt/slides/slide1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/><Override PartName="/ppt/slides/slide2.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slide+xml"/><Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/><Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/></Types>"#
    );
    let rels = format!(
        r#"{XML}<Relationships xmlns="{PKG_REL}"><Relationship Id="rId1" Type="{REL}/officeDocument" Target="ppt/presentation.xml"/></Relationships>"#
    );
    let pres = format!(
        r#"{XML}<p:presentation xmlns:a="{A}" xmlns:r="{NS_R}" xmlns:p="{P}"><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst><p:sldId id="256" r:id="rId2"/><p:sldId id="257" r:id="rId3"/></p:sldIdLst><p:sldSz cx="12192000" cy="6858000"/></p:presentation>"#
    );
    let pres_rels = format!(
        r#"{XML}<Relationships xmlns="{PKG_REL}"><Relationship Id="rId1" Type="{REL}/slideMaster" Target="slideMasters/slideMaster1.xml"/><Relationship Id="rId2" Type="{REL}/slide" Target="slides/slide1.xml"/><Relationship Id="rId3" Type="{REL}/slide" Target="slides/slide2.xml"/></Relationships>"#
    );
    let slide_rels = format!(
        r#"{XML}<Relationships xmlns="{PKG_REL}"><Relationship Id="rId1" Type="{REL}/slideLayout" Target="../slideLayouts/slideLayout1.xml"/></Relationships>"#
    );
    let title = |id: u32, t: &str| {
        format!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="Заголовок 1"/><p:cNvSpPr/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="ru-RU" dirty="0"/><a:t>{t}</a:t></a:r></a:p></p:txBody></p:sp>"#
        )
    };
    let s1 = format!(
        r#"{XML}<p:sld xmlns:a="{A}" xmlns:r="{NS_R}" xmlns:p="{P}"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{}<p:sp><p:nvSpPr><p:cNvPr id="3" name="Содержимое"/><p:cNvSpPr/><p:nvPr><p:ph idx="1"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="ru-RU" b="1" sz="2400"><a:solidFill><a:srgbClr val="C00000"/></a:solidFill></a:rPr><a:t>Выручка: </a:t></a:r><a:r><a:rPr lang="ru-RU" sz="2400"/><a:t>5,4 млн ₽</a:t></a:r><a:endParaRPr lang="ru-RU"/></a:p></p:txBody></p:sp></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#,
        title(2, "Итоги квартала")
    );
    let tc = |t: &str| {
        format!(
            r#"<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:r><a:rPr lang="ru-RU" i="1"/><a:t>{t}</a:t></a:r></a:p></a:txBody><a:tcPr/></a:tc>"#
        )
    };
    let s2 = format!(
        r#"{XML}<p:sld xmlns:a="{A}" xmlns:r="{NS_R}" xmlns:p="{P}"><p:cSld><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>{}<p:graphicFrame><p:nvGraphicFramePr><p:cNvPr id="4" name="Таблица 1"/><p:cNvGraphicFramePr/><p:nvPr/></p:nvGraphicFramePr><p:xfrm><a:off x="0" y="0"/><a:ext cx="6000000" cy="1000000"/></p:xfrm><a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/table"><a:tbl><a:tblGrid><a:gridCol w="3000000"/><a:gridCol w="3000000"/></a:tblGrid><a:tr h="370840">{}{}</a:tr><a:tr h="370840">{}<a:tc><a:txBody><a:bodyPr/><a:lstStyle/><a:p><a:endParaRPr lang="ru-RU"/></a:p></a:txBody><a:tcPr/></a:tc></a:tr></a:tbl></a:graphicData></a:graphic></p:graphicFrame></p:spTree></p:cSld></p:sld>"#,
        title(2, "Тарифы"),
        tc("Тариф"),
        tc("Цена"),
        tc("Базовый"),
    );
    let layout = format!(
        r#"{XML}<p:sldLayout xmlns:a="{A}" xmlns:r="{NS_R}" xmlns:p="{P}" type="titleAndBody"><p:cSld name="Заголовок и объект"><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld></p:sldLayout>"#
    );
    let layout_rels = format!(
        r#"{XML}<Relationships xmlns="{PKG_REL}"><Relationship Id="rId1" Type="{REL}/slideMaster" Target="../slideMasters/slideMaster1.xml"/></Relationships>"#
    );
    let master = format!(
        r#"{XML}<p:sldMaster xmlns:a="{A}" xmlns:r="{NS_R}" xmlns:p="{P}"><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="F2F2F2"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree><p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/></p:spTree></p:cSld><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>"#
    );
    let master_rels = format!(
        r#"{XML}<Relationships xmlns="{PKG_REL}"><Relationship Id="rId1" Type="{REL}/slideLayout" Target="../slideLayouts/slideLayout1.xml"/></Relationships>"#
    );
    zip(
        path,
        &[
            ("[Content_Types].xml", ct),
            ("_rels/.rels", rels),
            ("ppt/presentation.xml", pres),
            ("ppt/_rels/presentation.xml.rels", pres_rels),
            ("ppt/slides/slide1.xml", s1),
            ("ppt/slides/_rels/slide1.xml.rels", slide_rels.clone()),
            ("ppt/slides/slide2.xml", s2),
            ("ppt/slides/_rels/slide2.xml.rels", slide_rels),
            ("ppt/slideLayouts/slideLayout1.xml", layout),
            ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", layout_rels),
            ("ppt/slideMasters/slideMaster1.xml", master),
            ("ppt/slideMasters/_rels/slideMaster1.xml.rels", master_rels),
        ],
    )
}
