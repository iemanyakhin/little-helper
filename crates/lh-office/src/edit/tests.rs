//! Scenarios of spec office-edit (round-trip fidelity, operations, validation, versions).

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use super::*;
use crate::fixtures_rich;

fn raw_entries(bytes: &[u8]) -> BTreeMap<String, (u32, Vec<u8>)> {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).unwrap();
    let mut out = BTreeMap::new();
    for i in 0..z.len() {
        let mut f = z.by_index_raw(i).unwrap();
        let mut b = Vec::new();
        f.read_to_end(&mut b).unwrap();
        out.insert(f.name().unwrap().into_owned(), (f.crc32(), b));
    }
    out
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut z = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).unwrap();
    let mut s = String::new();
    z.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

/// Every part not in `changed` is byte-for-byte the same zip entry; returns the changed names.
fn assert_untouched(before: &[u8], after: &[u8], changed: &[&str]) {
    let a = raw_entries(before);
    let b = raw_entries(after);
    for (name, entry) in &a {
        if changed.contains(&name.as_str()) {
            continue;
        }
        let other = b.get(name).unwrap_or_else(|| panic!("{name} is missing"));
        assert_eq!(entry, other, "{name} changed");
    }
}

fn names(a: &[u8]) -> Vec<String> {
    raw_entries(a).into_keys().collect()
}

fn fixture(kind: &str) -> (tempfile::TempDir, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let p = match kind {
        "xlsx" => {
            let p = d.path().join("Бюджет.xlsx");
            fixtures_rich::xlsx_budget(&p).unwrap();
            p
        }
        "docx" => {
            let p = d.path().join("Отчёт.docx");
            fixtures_rich::docx_report(&p).unwrap();
            p
        }
        _ => {
            let p = d.path().join("Квартал.pptx");
            fixtures_rich::pptx_deck(&p).unwrap();
            p
        }
    };
    (d, p)
}

fn ops(json: &str) -> Vec<Op> {
    serde_json::from_str(json).unwrap()
}

fn block_text(path: &Path, bytes: &[u8], key: &str) -> String {
    let tmp = tempfile::tempdir().unwrap();
    let p = tmp.path().join(path.file_name().unwrap());
    std::fs::write(&p, bytes).unwrap();
    let doc = crate::read(&p, &crate::Limits::default()).unwrap();
    doc.blocks
        .iter()
        .find(|b| b.locator.key() == key)
        .unwrap_or_else(|| {
            panic!(
                "no block {key}: {:?}",
                doc.blocks
                    .iter()
                    .map(|b| b.locator.key())
                    .collect::<Vec<_>>()
            )
        })
        .text
        .clone()
}

#[test]
fn set_cell_keeps_style_and_untouched_parts() {
    let (_d, p) = fixture("xlsx");
    let before = std::fs::read(&p).unwrap();
    let plan = plan(
        &p,
        &ops(r#"[{"op":"set_cell","cell":"Бюджет!C4","value":1800},
                 {"op":"set_cell","cell":"Бюджет!B4","value":"Дом"}]"#),
    )
    .unwrap();
    assert_eq!(
        plan.changes,
        vec![
            Change {
                locator: "Бюджет!C4".into(),
                before: "1500".into(),
                after: "1800".into()
            },
            Change {
                locator: "Бюджет!B4".into(),
                before: "Офис".into(),
                after: "Дом".into()
            },
        ]
    );
    // the sheet, and the calculation chain with its references
    assert_eq!(
        plan.parts,
        vec![
            "-xl/calcChain.xml",
            "[Content_Types].xml",
            "xl/_rels/workbook.xml.rels",
            "xl/worksheets/sheet1.xml"
        ]
    );
    assert_untouched(
        &before,
        &plan.bytes,
        &[
            "xl/worksheets/sheet1.xml",
            "xl/calcChain.xml",
            "[Content_Types].xml",
            "xl/_rels/workbook.xml.rels",
        ],
    );
    let old = part(&before, "xl/worksheets/sheet1.xml");
    let new = part(&plan.bytes, "xl/worksheets/sheet1.xml");
    assert!(new.contains(r#"<c r="C4" s="2"><v>1800</v></c>"#), "{new}");
    assert!(new.contains(r#"t="inlineStr"><is><t xml:space="preserve">Дом</t>"#));
    // everything else in the sheet is the same text: rows 3, 5–7, merged cells,
    // conditional formatting, data validation
    let strip = |s: &str| {
        let i = s.find(r#"<row r="4""#).unwrap();
        let j = i + s[i..].find("</row>").unwrap();
        format!("{}{}", &s[..i], &s[j..])
    };
    assert_eq!(strip(&old), strip(&new));
    let wb = part(&plan.bytes, "xl/workbook.xml");
    assert!(
        !wb.contains("fullCalcOnLoad"),
        "values only: no recalculation flag"
    );
    assert!(!names(&plan.bytes).contains(&"xl/calcChain.xml".to_string()));
    assert!(!part(&plan.bytes, "[Content_Types].xml").contains("calcChain"));
    assert!(!part(&plan.bytes, "xl/_rels/workbook.xml.rels").contains("calcChain"));
    let row = block_text(&p, &plan.bytes, "Бюджет!A4:C4");
    assert!(row.contains("B4: Дом") && row.contains("C4: 1800"), "{row}");
}

#[test]
fn set_formula_requests_recalculation() {
    let (_d, p) = fixture("xlsx");
    let plan = plan(
        &p,
        &ops(
            r#"[{"op":"set_formula","cell":"Итоги!B2","formula":"=SUM(Бюджет!C3:C6)/4"},
                 {"op":"set_formula","cell":"Бюджет!C7","formula":"SUM(C3:C5)"}]"#,
        ),
    )
    .unwrap();
    assert_eq!(plan.changes[0].before, "");
    assert_eq!(plan.changes[0].after, "=SUM(Бюджет!C3:C6)/4");
    assert_eq!(plan.changes[1].before, "=SUM(C3:C6)");
    let wb = part(&plan.bytes, "xl/workbook.xml");
    assert!(
        wb.contains(r#"<calcPr calcId="191029" fullCalcOnLoad="1"/>"#),
        "{wb}"
    );
    let s2 = part(&plan.bytes, "xl/worksheets/sheet2.xml");
    assert!(
        s2.contains(r#"<row r="2"><c r="B2"><f>SUM(Бюджет!C3:C6)/4</f></c></row>"#),
        "{s2}"
    );
    let s1 = part(&plan.bytes, "xl/worksheets/sheet1.xml");
    assert!(
        s1.contains(r#"<c r="C7" s="2"><f>SUM(C3:C5)</f></c>"#),
        "{s1}"
    );
}

#[test]
fn insert_rows_shifts_formulas_and_ranges() {
    let (_d, p) = fixture("xlsx");
    let plan = plan(
        &p,
        &ops(r#"[{"op":"insert_rows","sheet":"Бюджет","at":5,"count":2}]"#),
    )
    .unwrap();
    let s1 = part(&plan.bytes, "xl/worksheets/sheet1.xml");
    assert!(
        s1.contains(r#"<c r="C9" s="2"><f>SUM(C3:C8)</f><v>91500</v></c>"#),
        "{s1}"
    );
    assert!(
        s1.contains(r#"<row r="7" spans="1:3"><c r="A7" t="s"><v>6</v></c>"#),
        "{s1}"
    );
    assert!(s1.contains(r#"<dimension ref="A1:C9"/>"#));
    assert!(s1.contains(r#"<mergeCell ref="A1:C1"/>"#));
    assert!(s1.contains(r#"<conditionalFormatting sqref="C3:C8">"#));
    assert!(s1.contains("<formula>$C$9/2</formula>"));
    assert!(s1.contains(r#"<dataValidation type="list" allowBlank="1" sqref="B3:B8">"#));
    let s2 = part(&plan.bytes, "xl/worksheets/sheet2.xml");
    assert!(s2.contains("<f>Бюджет!C9*2</f>"), "{s2}");
    let wb = part(&plan.bytes, "xl/workbook.xml");
    assert!(
        wb.contains(r#"<definedName name="Итого">Бюджет!$C$9</definedName>"#),
        "{wb}"
    );
    assert!(wb.contains("fullCalcOnLoad=\"1\""));
    let locs: Vec<&str> = plan.changes.iter().map(|c| c.locator.as_str()).collect();
    assert_eq!(locs, vec!["Бюджет!5:6", "Бюджет!C9", "Итоги!B1", "Итого"]);
    assert_eq!(plan.changes[1].before, "=SUM(C3:C6)");
    assert_eq!(plan.changes[1].after, "=SUM(C3:C8)");
    // reads back: the moved row
    assert!(block_text(&p, &plan.bytes, "Бюджет!A7:C7").contains("A7: Еда"));
}

#[test]
fn delete_rows_shows_the_deleted_row_and_shrinks_ranges() {
    let (_d, p) = fixture("xlsx");
    let plan = plan(
        &p,
        &ops(r#"[{"op":"delete_rows","sheet":"Бюджет","at":4}]"#),
    )
    .unwrap();
    assert_eq!(
        plan.changes[0],
        Change {
            locator: "Бюджет!4:4".into(),
            before: "A4: Связь | B4: Офис | C4: 1500".into(),
            after: "".into()
        }
    );
    let s1 = part(&plan.bytes, "xl/worksheets/sheet1.xml");
    assert!(s1.contains("<f>SUM(C3:C5)</f>"), "{s1}");
    assert!(s1.contains(r#"<conditionalFormatting sqref="C3:C5">"#));
    assert!(!s1.contains("Связь") && !s1.contains(r#"<row r="7""#));
}

#[test]
fn row_operations_refuse_what_they_cannot_keep() {
    let (_d, p) = fixture("xlsx");
    let e = plan(
        &p,
        &ops(r#"[{"op":"delete_rows","sheet":"Бюджет","at":1}]"#),
    )
    .unwrap_err();
    assert!(e.to_string().contains("merged range A1:C1"), "{e}");
}

#[test]
fn invalid_operations_are_refused_before_anything_changes() {
    let (_d, x) = fixture("xlsx");
    let (_e, w) = fixture("docx");
    let before = std::fs::read(&x).unwrap();
    let cases: Vec<(&Path, &str, &str)> = vec![
        (
            &x,
            r#"[{"op":"set_cell","cell":"Нет!A1","value":1}]"#,
            "no sheet «Нет»; sheets: Бюджет, Итоги",
        ),
        (
            &x,
            r#"[{"op":"set_cell","cell":"Бюджет!1A","value":1}]"#,
            "is not a cell address",
        ),
        (
            &x,
            r#"[{"op":"set_cell","cell":"A1","value":"=1+1"}]"#,
            "use set_formula",
        ),
        (
            &x,
            r#"[{"op":"replace_text","find":"a","replace":"b"}]"#,
            "does not apply to xlsx",
        ),
        (
            &x,
            r#"[{"op":"insert_rows","at":1,"count":0}]"#,
            "count must be",
        ),
        (&x, "[]", "no operations"),
        (
            &w,
            r#"[{"op":"replace_text","find":"нет такого","replace":"b"}]"#,
            "is not in the document text",
        ),
        (
            &w,
            r#"[{"op":"table_cell","table":2,"row":1,"col":1,"text":"x"}]"#,
            "no table 2: the document has 1",
        ),
        (
            &w,
            r#"[{"op":"add_paragraph","after":9,"text":"x"}]"#,
            "no paragraph 9: the document has 4",
        ),
        (
            &w,
            r#"[{"op":"replace_text","find":"Итоги","replace":"Итоги","paragraph":1}]"#,
            "change nothing",
        ),
    ];
    for (path, json, want) in cases {
        let e = plan(path, &ops(json)).unwrap_err().to_string();
        assert!(e.contains(want), "{json}: {e}");
    }
    assert_eq!(std::fs::read(&x).unwrap(), before);
    // unknown fields are rejected by the schema of operations
    assert!(
        serde_json::from_str::<Vec<Op>>(r#"[{"op":"set_cell","cell":"A1","value":1,"x":1}]"#)
            .is_err()
    );
    let e = plan(
        Path::new("/tmp/a.pdf"),
        &ops(r#"[{"op":"set_cell","cell":"A1","value":1}]"#),
    )
    .unwrap_err();
    assert!(e.to_string().contains("cannot be edited"), "{e}");
}

#[test]
fn docx_replace_across_runs_keeps_run_formatting() {
    let (_d, p) = fixture("docx");
    let before = std::fs::read(&p).unwrap();
    let plan = plan(
        &p,
        &ops(r#"[{"op":"replace_text","find":"за ноябрь выросла","replace":"за декабрь выросла","paragraph":2}]"#),
    )
    .unwrap();
    assert_eq!(plan.parts, vec!["word/document.xml"]);
    assert_untouched(&before, &plan.bytes, &["word/document.xml"]);
    assert_eq!(
        plan.changes,
        vec![Change {
            locator: "paragraph 2".into(),
            before: "Выручка за ноябрь выросла на 12% к октябрю.".into(),
            after: "Выручка за декабрь выросла на 12% к октябрю.".into()
        }]
    );
    let doc = part(&plan.bytes, "word/document.xml");
    assert!(
        doc.contains(r#"<w:r><w:t xml:space="preserve">Выручка за декабрь выросла</w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t xml:space="preserve"> на 12%</w:t></w:r><w:r><w:rPr><w:i/></w:rPr>"#),
        "{doc}"
    );
    assert_eq!(
        block_text(&p, &plan.bytes, "paragraph 2"),
        "Выручка за декабрь выросла на 12% к октябрю."
    );
}

#[test]
fn docx_table_cell_and_new_paragraph() {
    let (_d, p) = fixture("docx");
    let plan = plan(
        &p,
        &ops(
            r#"[{"op":"table_cell","table":1,"row":2,"col":2,"text":"5 600 000"},
                 {"op":"add_paragraph","after":2,"text":"Расходы снизились."},
                 {"op":"add_paragraph","after":1,"text":"Кратко."}]"#,
        ),
    )
    .unwrap();
    let doc = part(&plan.bytes, "word/document.xml");
    assert!(
        doc.contains(r#"<w:rPr><w:sz w:val="20"/></w:rPr><w:t>5 600 000</w:t>"#),
        "{doc}"
    );
    // after a body paragraph: its paragraph and run properties
    assert!(doc.contains(r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr><w:r><w:t xml:space="preserve">Расходы снизились.</w:t></w:r></w:p>"#), "{doc}");
    // after a heading: formatted like the next body paragraph, not as a heading
    assert!(doc.contains(r#"<w:p><w:pPr><w:jc w:val="both"/></w:pPr><w:r><w:t xml:space="preserve">Кратко.</w:t></w:r></w:p>"#), "{doc}");
    assert_eq!(doc.matches("<w:sectPr").count(), 1);
    assert_eq!(
        block_text(&p, &plan.bytes, "table 1 row 2"),
        "Выручка | 5 600 000"
    );
    assert_eq!(block_text(&p, &plan.bytes, "paragraph 2"), "Кратко.");
    assert_eq!(
        block_text(&p, &plan.bytes, "paragraph 4"),
        "Расходы снизились."
    );
    assert_eq!(plan.changes[1].locator, "after paragraph 2");
}

#[test]
fn pptx_replace_text_and_table_cell_keep_runs() {
    let (_d, p) = fixture("pptx");
    let before = std::fs::read(&p).unwrap();
    let plan = plan(
        &p,
        &ops(r#"[{"op":"replace_text","find":"5,4 млн","replace":"5,6 млн","slide":1,"shape":"Содержимое"},
                 {"op":"table_cell","slide":2,"row":2,"col":2,"text":"990 ₽"},
                 {"op":"replace_text","find":"Тариф","replace":"План"}]"#),
    )
    .unwrap();
    assert_eq!(
        plan.parts,
        vec!["ppt/slides/slide1.xml", "ppt/slides/slide2.xml"]
    );
    assert_untouched(
        &before,
        &plan.bytes,
        &["ppt/slides/slide1.xml", "ppt/slides/slide2.xml"],
    );
    let s1 = part(&plan.bytes, "ppt/slides/slide1.xml");
    assert!(s1.contains(r#"<a:rPr lang="ru-RU" b="1" sz="2400"><a:solidFill><a:srgbClr val="C00000"/></a:solidFill></a:rPr><a:t>Выручка: </a:t>"#));
    assert!(s1.contains("<a:t>5,6 млн ₽</a:t>"), "{s1}");
    let s2 = part(&plan.bytes, "ppt/slides/slide2.xml");
    assert!(
        s2.contains(r#"<a:p><a:r><a:t>990 ₽</a:t></a:r><a:endParaRPr lang="ru-RU"/></a:p>"#),
        "{s2}"
    );
    assert!(
        s2.contains(r#"<a:rPr lang="ru-RU" i="1"/><a:t>План</a:t>"#),
        "{s2}"
    );
    let locs: Vec<&str> = plan.changes.iter().map(|c| c.locator.as_str()).collect();
    assert_eq!(
        locs,
        vec![
            "slide 1 › Содержимое",
            "slide 2 › table 1 row 2 col 2",
            "slide 2 › Заголовок 1",
            "slide 2 › Таблица 1"
        ]
    );
    let e = super::plan(
        &p,
        &ops(r#"[{"op":"replace_text","find":"x","replace":"y","slide":1,"shape":"Нет"}]"#),
    )
    .unwrap_err();
    assert!(e.to_string().contains("no shape named «Нет»"), "{e}");
}

#[test]
fn apply_keeps_the_previous_version_and_undo_restores_it() {
    let (d, p) = fixture("xlsx");
    let original = std::fs::read(&p).unwrap();
    let store = Versions::new(d.path().join("versions"));
    let v = store
        .apply(
            &p,
            &ops(r#"[{"op":"set_cell","cell":"Бюджет!C4","value":1800}]"#),
        )
        .unwrap();
    let edited = std::fs::read(&p).unwrap();
    assert_ne!(edited, original);
    assert_eq!(std::fs::read(&v.saved).unwrap(), original);
    assert_eq!(store.last_for(&p).unwrap().id, v.id);
    assert_eq!(store.get(&v.id[..8]).unwrap().changes, v.changes);
    // no temporary files are left next to the document
    let left: Vec<_> = std::fs::read_dir(d.path())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains("lh-tmp"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    let u = store.undo(&v.id, false).unwrap();
    assert!(u.undone.is_some());
    assert_eq!(std::fs::read(&p).unwrap(), original);
    assert!(
        store
            .undo(&v.id, false)
            .unwrap_err()
            .to_string()
            .contains("already undone")
    );
    assert!(store.last_for(&p).is_none());
}

#[test]
fn undo_refuses_when_the_file_changed_after_the_edit() {
    let (d, p) = fixture("docx");
    let original = std::fs::read(&p).unwrap();
    let store = Versions::new(d.path().join("versions"));
    let v = store
        .apply(
            &p,
            &ops(r#"[{"op":"replace_text","find":"Итоги","replace":"Сводка"}]"#),
        )
        .unwrap();
    fixtures_rich::pptx_deck(&p).unwrap(); // someone saved something else there
    let changed = std::fs::read(&p).unwrap();
    let e = store.undo(&v.id, false).unwrap_err();
    assert!(e.to_string().contains("changed after the edit"), "{e}");
    assert_eq!(std::fs::read(&p).unwrap(), changed);
    store.undo(&v.id, true).unwrap();
    assert_eq!(std::fs::read(&p).unwrap(), original);
    assert_eq!(
        std::fs::read(d.path().join("versions").join(&v.id).join("current.docx")).unwrap(),
        changed
    );
}

#[test]
fn apply_writes_nothing_when_the_file_changed_meanwhile() {
    let (d, p) = fixture("xlsx");
    let original = std::fs::read(&p).unwrap();
    let o = ops(r#"[{"op":"set_cell","cell":"A1","value":"x"}]"#);
    let planned = plan_bytes(Format::Xlsx, original.clone(), &o).unwrap();
    std::fs::write(&p, b"other").unwrap();
    let store = Versions::new(d.path().join("versions"));
    let e = store.commit(&p, &o, &original, planned).unwrap_err();
    assert!(
        e.to_string()
            .contains("changed while the edit was prepared"),
        "{e}"
    );
    assert_eq!(std::fs::read(&p).unwrap(), b"other");
    assert!(store.list().is_empty());
}

#[test]
fn diff_text_for_approval() {
    let changes: Vec<Change> = (1..=4)
        .map(|i| Change {
            locator: format!("Лист1!B{i}"),
            before: "a\tb".into(),
            after: "x".repeat(30),
        })
        .collect();
    let s = describe(Path::new("/d/budget.xlsx"), &changes, 3, 10);
    let lines: Vec<&str> = s.lines().collect();
    assert_eq!(lines[0], "office diff: /d/budget.xlsx · 4 change(s)");
    assert_eq!(lines[1], "Лист1!B1\ta b\txxxxxxxxxx…");
    assert_eq!(lines[4], "… 1 more");
}
