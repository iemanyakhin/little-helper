//! DOCX edits on `word/document.xml`: `replace_text`, `table_cell`, `add_paragraph`.
//! Paragraph and table numbers are those of the reader (`office_read`): body paragraphs are
//! numbered among non-empty ones outside tables, tables among outermost tables. Operations
//! apply in order, each to the document as the previous ones left it.

use std::collections::HashMap;

use super::package::{Package, esc, splice};
use super::words::{self, Para, paragraphs};
use super::xml::{Elem, elements, get_attr, prefix_of};
use super::{Change, Op};
use crate::{Error, Result};

const PART: &str = "word/document.xml";

fn invalid(m: impl Into<String>) -> Error {
    Error::Invalid(m.into())
}

struct View {
    els: Vec<Elem>,
    paras: Vec<Para>,
}

impl View {
    fn new(xml: &str) -> Result<View> {
        let els = elements(xml, PART)?;
        let paras = paragraphs(&els);
        Ok(View { els, paras })
    }

    fn in_table(&self, p: &Para) -> bool {
        p.ancestors.iter().any(|&a| self.els[a].local == "tbl")
    }

    fn nested(&self, p: &Para) -> bool {
        p.ancestors.iter().any(|&a| self.els[a].local == "p")
    }

    /// Body paragraphs as the reader numbers them: (number, index into `paras`).
    fn body(&self, xml: &str) -> Vec<(u32, usize)> {
        let mut n = 0;
        let mut out = Vec::new();
        for (i, p) in self.paras.iter().enumerate() {
            if self.in_table(p) || self.nested(p) {
                continue;
            }
            if words::text(xml, &self.els, p).trim().is_empty() {
                continue;
            }
            n += 1;
            out.push((n, i));
        }
        out
    }

    fn tables(&self) -> Vec<usize> {
        self.els
            .iter()
            .enumerate()
            .filter(|(i, e)| {
                e.local == "tbl"
                    && !self
                        .els
                        .iter()
                        .enumerate()
                        .any(|(j, o)| o.local == "tbl" && words::contains(&self.els, j, *i))
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Direct children of `parent` with this local name.
    fn children(&self, parent: usize, local: &str) -> Vec<usize> {
        let d = self.els[parent].depth + 1;
        self.els
            .iter()
            .enumerate()
            .filter(|(i, e)| {
                e.local == local && e.depth == d && words::contains(&self.els, parent, *i)
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// Paragraphs of a cell (not those of tables nested in it).
    fn cell_paras(&self, tc: usize) -> Vec<&Para> {
        self.paras
            .iter()
            .filter(|p| {
                words::contains(&self.els, tc, p.elem)
                    && !p
                        .ancestors
                        .iter()
                        .any(|&a| self.els[a].local == "tbl" && words::contains(&self.els, tc, a))
            })
            .collect()
    }

    /// `paragraph N` or `table T row R col C` for a paragraph.
    fn label(&self, xml: &str, idx: usize) -> String {
        if let Some((n, _)) = self.body(xml).into_iter().find(|(_, i)| *i == idx) {
            return format!("paragraph {n}");
        }
        let p = &self.paras[idx];
        for (t, &tbl) in self.tables().iter().enumerate() {
            if !words::contains(&self.els, tbl, p.elem) {
                continue;
            }
            for (r, &tr) in self.children(tbl, "tr").iter().enumerate() {
                for (c, &tc) in self.children(tr, "tc").iter().enumerate() {
                    if words::contains(&self.els, tc, p.elem) {
                        return format!("table {} row {} col {}", t + 1, r + 1, c + 1);
                    }
                }
            }
        }
        "text".into()
    }
}

pub fn apply(pkg: &mut Package, ops: &[Op], changes: &mut Vec<Change>) -> Result<()> {
    let mut xml = pkg.require(PART)?;
    let styles = match pkg.part("word/styles.xml")? {
        Some(s) => crate::docx::heading_styles(&s),
        None => HashMap::new(),
    };
    for op in ops {
        let v = View::new(&xml)?;
        let edits = match op {
            Op::ReplaceText {
                find,
                replace,
                paragraph,
                slide: None,
                shape: None,
            } => replace_text(&xml, &v, find, replace, *paragraph, changes)?,
            Op::TableCell {
                table,
                row,
                col,
                text,
                slide: None,
            } => table_cell(&xml, &v, *table, *row, *col, text, changes)?,
            Op::AddParagraph { after, text, style } => {
                add_paragraph(&xml, &v, &styles, *after, text, style.as_deref(), changes)?
            }
            Op::ReplaceText { .. } | Op::TableCell { .. } => {
                return Err(invalid("`slide` and `shape` apply to presentations only"));
            }
            _ => {
                return Err(invalid(
                    "this operation is not available for Word documents",
                ));
            }
        };
        xml = splice(&xml, edits)?;
    }
    pkg.set(PART, xml)
}

fn replace_text(
    xml: &str,
    v: &View,
    find: &str,
    replace: &str,
    paragraph: Option<u32>,
    changes: &mut Vec<Change>,
) -> Result<Vec<(usize, usize, String)>> {
    let targets: Vec<usize> = match paragraph {
        Some(n) => {
            let body = v.body(xml);
            let (_, i) = body.iter().find(|(k, _)| *k == n).ok_or_else(|| {
                invalid(format!(
                    "no paragraph {n}: the document has {} non-empty paragraphs",
                    body.len()
                ))
            })?;
            vec![*i]
        }
        None => (0..v.paras.len()).collect(),
    };
    let mut edits = Vec::new();
    let mut total = 0;
    for i in targets {
        let p = &v.paras[i];
        let (e, n) = words::replace_in(xml, &v.els, p, find, replace, true);
        if n == 0 {
            continue;
        }
        total += n;
        let before = words::text(xml, &v.els, p);
        changes.push(Change {
            locator: v.label(xml, i),
            after: before.replace(find, replace),
            before,
        });
        edits.extend(e);
    }
    if total == 0 {
        return Err(invalid(match paragraph {
            Some(n) => format!("«{find}» is not in paragraph {n}"),
            None => format!("«{find}» is not in the document text"),
        }));
    }
    Ok(edits)
}

fn table_cell(
    xml: &str,
    v: &View,
    table: u32,
    row: u32,
    col: u32,
    text: &str,
    changes: &mut Vec<Change>,
) -> Result<Vec<(usize, usize, String)>> {
    let tables = v.tables();
    let tbl = *tables
        .get((table as usize).wrapping_sub(1))
        .ok_or_else(|| {
            invalid(format!(
                "no table {table}: the document has {}",
                tables.len()
            ))
        })?;
    let rows = v.children(tbl, "tr");
    let tr = *rows
        .get((row as usize).wrapping_sub(1))
        .ok_or_else(|| invalid(format!("table {table} has {} rows, not {row}", rows.len())))?;
    let cells = v.children(tr, "tc");
    let tc = *cells.get((col as usize).wrapping_sub(1)).ok_or_else(|| {
        invalid(format!(
            "row {row} of table {table} has {} cells, not {col}",
            cells.len()
        ))
    })?;
    let paras = v.cell_paras(tc);
    let before = paras
        .iter()
        .map(|p| words::text(xml, &v.els, p))
        .collect::<Vec<_>>()
        .join(" ");
    changes.push(Change {
        locator: format!("table {table} row {row} col {col}"),
        before,
        after: text.to_string(),
    });
    words::set_text(xml, &v.els, &paras, text, true, false)
}

fn add_paragraph(
    xml: &str,
    v: &View,
    styles: &HashMap<String, u8>,
    after: u32,
    text: &str,
    style: Option<&str>,
    changes: &mut Vec<Change>,
) -> Result<Vec<(usize, usize, String)>> {
    if text.trim().is_empty() {
        return Err(invalid("the new paragraph is empty"));
    }
    let body = v.body(xml);
    let pos = body.iter().position(|(k, _)| *k == after).ok_or_else(|| {
        invalid(format!(
            "no paragraph {after}: the document has {} non-empty paragraphs",
            body.len()
        ))
    })?;
    let anchor = &v.paras[body[pos].1];
    let heading = |p: &Para| {
        ppr(xml, v, p).is_some_and(|x| {
            x.contains("outlineLvl") || pstyle(&x).is_some_and(|s| styles.contains_key(&s))
        })
    };
    // formatting comes from the anchor, or (after a heading) from the next body paragraph
    let model = if heading(anchor) {
        body.get(pos + 1)
            .map(|(_, i)| &v.paras[*i])
            .filter(|p| !heading(p))
    } else {
        Some(anchor)
    };
    let a = &v.els[anchor.elem];
    let pre = prefix_of(&xml[a.start..a.tag_end]);
    let p_pr = match style {
        Some(s) => format!(
            "<{pre}pPr><{pre}pStyle {pre}val=\"{}\"/></{pre}pPr>",
            esc(s)
        ),
        None => model
            .and_then(|m| ppr(xml, v, m))
            .map(|x| strip_sect(&x))
            .unwrap_or_default(),
    };
    let r_pr = model.and_then(|m| first_rpr(xml, v, m)).unwrap_or_default();
    let new = format!(
        "<{pre}p>{p_pr}<{pre}r>{r_pr}<{pre}t xml:space=\"preserve\">{}</{pre}t></{pre}r></{pre}p>",
        esc(text)
    );
    changes.push(Change {
        locator: format!("after paragraph {after}"),
        before: String::new(),
        after: text.to_string(),
    });
    Ok(vec![(a.end, a.end, new)])
}

/// Raw `w:pPr` of a paragraph (direct child).
fn ppr(xml: &str, v: &View, p: &Para) -> Option<String> {
    let d = v.els[p.elem].depth + 1;
    v.els
        .iter()
        .enumerate()
        .find(|(i, e)| e.local == "pPr" && e.depth == d && words::contains(&v.els, p.elem, *i))
        .map(|(_, e)| xml[e.start..e.end].to_string())
}

/// Raw `w:rPr` of the paragraph's first run.
fn first_rpr(xml: &str, v: &View, p: &Para) -> Option<String> {
    let d = v.els[p.elem].depth + 1;
    let (ri, r) = v
        .els
        .iter()
        .enumerate()
        .find(|(i, e)| e.local == "r" && e.depth == d && words::contains(&v.els, p.elem, *i))?;
    v.els
        .iter()
        .enumerate()
        .find(|(i, e)| {
            e.local == "rPr" && e.depth == r.depth + 1 && words::contains(&v.els, ri, *i)
        })
        .map(|(_, e)| xml[e.start..e.end].to_string())
}

fn pstyle(ppr: &str) -> Option<String> {
    let i = ppr.find("pStyle")?;
    let start = ppr[..i].rfind('<')?;
    let end = ppr[i..].find('>')? + i + 1;
    get_attr(&ppr[start..end], "w:val").or_else(|| {
        let tag = &ppr[start..end];
        let p = prefix_of(tag);
        get_attr(tag, &format!("{p}val"))
    })
}

/// A paragraph's properties without a section break (`w:sectPr` ends a section; a copy
/// would start a new one).
fn strip_sect(ppr: &str) -> String {
    let Some(i) = ppr.find("sectPr") else {
        return ppr.to_string();
    };
    let Some(start) = ppr[..i].rfind('<') else {
        return ppr.to_string();
    };
    let tag = &ppr[start..];
    let pre = prefix_of(tag);
    let close = format!("</{pre}sectPr>");
    match ppr[start..].find(&close) {
        Some(e) => format!("{}{}", &ppr[..start], &ppr[start + e + close.len()..]),
        None => match ppr[start..].find("/>") {
            Some(e) => format!("{}{}", &ppr[..start], &ppr[start + e + 2..]),
            None => ppr.to_string(),
        },
    }
}
