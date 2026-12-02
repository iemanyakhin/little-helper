//! PPTX edits on slide parts: `replace_text` (a slide, a shape by name, or every slide) and
//! `table_cell` (a table of a slide). Slides are numbered in presentation order, shapes are
//! named by `p:cNvPr@name`, as `office_read` shows them. Runs keep their formatting.

use std::collections::BTreeMap;

use super::package::{Package, splice};
use super::words::{self, Para, paragraphs};
use super::xml::{Elem, elements, get_attr};
use super::{Change, Op};
use crate::{Error, Result};

fn invalid(m: impl Into<String>) -> Error {
    Error::Invalid(m.into())
}

/// Slide parts in presentation order.
fn slides(pkg: &mut Package) -> Result<Vec<String>> {
    let pres = pkg.require("ppt/presentation.xml")?;
    let rels_xml = pkg
        .part("ppt/_rels/presentation.xml.rels")?
        .unwrap_or_default();
    let mut rels = BTreeMap::new();
    for e in elements(&rels_xml, "presentation.xml.rels")? {
        if e.local == "Relationship" {
            let tag = &rels_xml[e.start..e.tag_end];
            if let (Some(id), Some(t)) = (get_attr(tag, "Id"), get_attr(tag, "Target")) {
                rels.insert(id, crate::ooxml::resolve("ppt", &t));
            }
        }
    }
    let mut out = Vec::new();
    for e in elements(&pres, "ppt/presentation.xml")? {
        if e.local == "sldId" {
            let tag = &pres[e.start..e.tag_end];
            if let Some(id) = get_attr(tag, "r:id")
                && let Some(t) = rels.get(&id)
            {
                out.push(t.clone());
            }
        }
    }
    Ok(out)
}

/// The shape (`sp`/`graphicFrame`) a paragraph belongs to and its name.
fn shape_of(xml: &str, els: &[Elem], p: &Para) -> Option<(usize, String)> {
    let sh = *p
        .ancestors
        .iter()
        .rev()
        .find(|&&a| matches!(els[a].local.as_str(), "sp" | "graphicFrame"))?;
    let name = els
        .iter()
        .find(|e| e.local == "cNvPr" && e.start > els[sh].start && e.end <= els[sh].end)
        .and_then(|e| get_attr(&xml[e.start..e.tag_end], "name"))
        .unwrap_or_default();
    Some((sh, name))
}

pub fn apply(pkg: &mut Package, ops: &[Op], changes: &mut Vec<Change>) -> Result<()> {
    let parts = slides(pkg)?;
    let mut texts: BTreeMap<usize, String> = BTreeMap::new();
    for op in ops {
        match op {
            Op::ReplaceText {
                find,
                replace,
                slide,
                shape,
                paragraph: None,
            } => {
                let range: Vec<usize> = match slide {
                    Some(n) => vec![slide_index(*n, parts.len())?],
                    None => (0..parts.len()).collect(),
                };
                let mut total = 0;
                for si in range {
                    let xml = match texts.get(&si) {
                        Some(x) => x.clone(),
                        None => pkg.require(&parts[si])?,
                    };
                    let els = elements(&xml, &parts[si])?;
                    let mut edits = Vec::new();
                    let mut shape_seen = shape.is_none();
                    for p in paragraphs(&els) {
                        let Some((_, name)) = shape_of(&xml, &els, &p) else {
                            continue;
                        };
                        if let Some(want) = shape {
                            if &name != want {
                                continue;
                            }
                            shape_seen = true;
                        }
                        let (e, n) = words::replace_in(&xml, &els, &p, find, replace, false);
                        if n == 0 {
                            continue;
                        }
                        total += n;
                        let before = words::text(&xml, &els, &p);
                        changes.push(Change {
                            locator: format!("slide {} › {name}", si + 1),
                            after: before.replace(find.as_str(), replace),
                            before,
                        });
                        edits.extend(e);
                    }
                    if !shape_seen && slide.is_some() {
                        return Err(invalid(format!(
                            "slide {} has no shape named «{}»",
                            si + 1,
                            shape.as_deref().unwrap_or("")
                        )));
                    }
                    if !edits.is_empty() {
                        texts.insert(si, splice(&xml, edits)?);
                    }
                }
                if total == 0 {
                    return Err(invalid(format!(
                        "«{find}» is not in the {}",
                        match (slide, shape) {
                            (Some(n), Some(s)) => format!("shape «{s}» of slide {n}"),
                            (Some(n), None) => format!("text of slide {n}"),
                            (None, Some(s)) => format!("shapes named «{s}»"),
                            (None, None) => "presentation text".into(),
                        }
                    )));
                }
            }
            Op::TableCell {
                slide: Some(n),
                table,
                row,
                col,
                text,
            } => {
                let si = slide_index(*n, parts.len())?;
                let xml = match texts.get(&si) {
                    Some(x) => x.clone(),
                    None => pkg.require(&parts[si])?,
                };
                let els = elements(&xml, &parts[si])?;
                let tables: Vec<usize> =
                    (0..els.len()).filter(|&i| els[i].local == "tbl").collect();
                let tbl = *tables
                    .get((*table as usize).wrapping_sub(1))
                    .ok_or_else(|| {
                        invalid(format!(
                            "slide {n} has {} tables, not {table}",
                            tables.len()
                        ))
                    })?;
                let child = |parent: usize, local: &str| -> Vec<usize> {
                    (0..els.len())
                        .filter(|&i| {
                            els[i].local == local
                                && els[i].depth == els[parent].depth + 1
                                && words::contains(&els, parent, i)
                        })
                        .collect()
                };
                let rows = child(tbl, "tr");
                let tr = *rows.get((*row as usize).wrapping_sub(1)).ok_or_else(|| {
                    invalid(format!(
                        "table {table} of slide {n} has {} rows, not {row}",
                        rows.len()
                    ))
                })?;
                let cells = child(tr, "tc");
                let tc = *cells.get((*col as usize).wrapping_sub(1)).ok_or_else(|| {
                    invalid(format!("row {row} has {} cells, not {col}", cells.len()))
                })?;
                let all = paragraphs(&els);
                let paras: Vec<&Para> = all
                    .iter()
                    .filter(|p| words::contains(&els, tc, p.elem))
                    .collect();
                let before = paras
                    .iter()
                    .map(|p| words::text(&xml, &els, p))
                    .collect::<Vec<_>>()
                    .join(" ");
                changes.push(Change {
                    locator: format!("slide {n} › table {table} row {row} col {col}"),
                    before,
                    after: text.clone(),
                });
                let edits = words::set_text(&xml, &els, &paras, text, false, true)?;
                texts.insert(si, splice(&xml, edits)?);
            }
            Op::TableCell { slide: None, .. } => {
                return Err(invalid("table_cell in a presentation needs `slide`"));
            }
            Op::ReplaceText {
                paragraph: Some(_), ..
            } => {
                return Err(invalid(
                    "`paragraph` applies to Word documents; use `slide` and `shape` in presentations",
                ));
            }
            _ => return Err(invalid("this operation is not available for presentations")),
        }
    }
    for (si, xml) in texts {
        pkg.set(&parts[si], xml)?;
    }
    Ok(())
}

fn slide_index(n: u32, count: usize) -> Result<usize> {
    if n == 0 || n as usize > count {
        return Err(invalid(format!(
            "no slide {n}: the presentation has {count} slides"
        )));
    }
    Ok(n as usize - 1)
}
