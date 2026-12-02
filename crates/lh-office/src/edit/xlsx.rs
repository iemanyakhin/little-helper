//! Surgical XLSX edits: `set_cell`, `set_formula`, `insert_rows`, `delete_rows`.
//!
//! A worksheet is split into the part before `<sheetData>`, its rows and the part after it.
//! Rows and cells keep their original bytes unless an operation touches them; touched cells
//! keep their style (`s`). Strings are written inline (`t="inlineStr"`), so
//! `sharedStrings.xml` is never rewritten. Row operations shift row numbers, formulas on every
//! sheet and in defined names, merged cells, conditional formatting, data validation and
//! hyperlinks, and refuse when charts, tables or pivot tables refer to the sheet (their ranges
//! are not rewritten yet). Any formula change sets `fullCalcOnLoad`; `calcChain.xml` is
//! dropped on every edit (Excel rebuilds it).

use std::collections::BTreeMap;

use super::formula::{self, MAX_ROW, RowOp, Scope};
use super::package::{Package, esc, splice};
use super::xml::{self, Elem, elements, get_attr, inner, prefix_of, set_attr};
use super::{CellValue, Change, MAX_ROWS, Op};
use crate::{Error, Result};

struct SheetInfo {
    name: String,
    part: String,
}

#[derive(Clone)]
struct CellX {
    col: u32,
    gap: String,
    raw: String,
}

#[derive(Clone)]
struct Row {
    r: u32,
    gap: String,
    open: String,
    cells: Vec<CellX>,
    /// Original bytes of the whole row (gap excluded) while untouched.
    raw: Option<String>,
    /// Text between the last cell and `</row>`.
    inner_tail: String,
}

struct Sheet {
    prefix: String,
    head: String,
    rows: Vec<Row>,
    tail: String,
    dirty: bool,
}

/// Facts of a cell needed to show and check it.
#[derive(Default, Debug)]
struct CellFacts {
    t: Option<String>,
    s: Option<String>,
    f: Option<String>,
    f_kind: Option<String>,
    f_ref: Option<String>,
    v: Option<String>,
    inline: Option<String>,
}

fn invalid(m: impl Into<String>) -> Error {
    Error::Invalid(m.into())
}

pub struct Book {
    sheets: Vec<SheetInfo>,
    shared: Vec<String>,
    loaded: BTreeMap<String, Sheet>,
    formulas_changed: bool,
}

impl Book {
    pub fn open(pkg: &mut Package) -> Result<Book> {
        let wb = pkg.require("xl/workbook.xml")?;
        let rels = rels(pkg, "xl/_rels/workbook.xml.rels")?;
        let mut sheets = Vec::new();
        for e in elements(&wb, "xl/workbook.xml")? {
            if e.local == "sheet" {
                let tag = &wb[e.start..e.tag_end];
                let name = get_attr(tag, "name").unwrap_or_default();
                let rid = attr_local(tag, "id").unwrap_or_default();
                if let Some(target) = rels.get(&rid) {
                    sheets.push(SheetInfo {
                        name,
                        part: crate::ooxml::resolve("xl", target),
                    });
                }
            }
        }
        if sheets.is_empty() {
            return Err(invalid("the workbook has no sheets"));
        }
        let shared = match pkg.part("xl/sharedStrings.xml")? {
            Some(x) => shared_strings(&x)?,
            None => vec![],
        };
        Ok(Book {
            sheets,
            shared,
            loaded: BTreeMap::new(),
            formulas_changed: false,
        })
    }

    fn sheet_part(&self, name: Option<&str>) -> Result<(String, String)> {
        let s = match name {
            None => &self.sheets[0],
            Some(n) => self
                .sheets
                .iter()
                .find(|s| s.name == n)
                .or_else(|| {
                    self.sheets
                        .iter()
                        .find(|s| s.name.to_lowercase() == n.to_lowercase())
                })
                .ok_or_else(|| {
                    invalid(format!(
                        "no sheet «{n}»; sheets: {}",
                        self.sheets
                            .iter()
                            .map(|s| s.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))
                })?,
        };
        Ok((s.name.clone(), s.part.clone()))
    }

    fn load(&mut self, pkg: &mut Package, part: &str) -> Result<()> {
        if !self.loaded.contains_key(part) {
            let xml = pkg.require(part)?;
            self.loaded
                .insert(part.to_string(), parse_sheet(&xml, part)?);
        }
        Ok(())
    }

    /// Apply one operation, recording changes.
    pub fn apply(&mut self, pkg: &mut Package, op: &Op, changes: &mut Vec<Change>) -> Result<()> {
        match op {
            Op::SetCell { cell, value } => {
                let (sheet, (r, c)) = self.cell_target(cell)?;
                let (name, part) = self.sheet_part(sheet.as_deref())?;
                self.load(pkg, &part)?;
                let new = match value {
                    CellValue::Number(n) if !n.is_finite() => {
                        return Err(invalid(format!("{cell}: the number is not finite")));
                    }
                    CellValue::Text(t) if t.starts_with('=') => {
                        return Err(invalid(format!(
                            "{cell}: the text starts with «=»; use set_formula for formulas"
                        )));
                    }
                    v => v.clone(),
                };
                let shared = self.shared.clone();
                let sh = self.loaded.get_mut(&part).expect("loaded");
                let before = sh.put(r, c, |old| cell_xml(r, c, old, &New::Value(&new)))?;
                changes.push(Change {
                    locator: format!("{name}!{}", crate::cell_name(r - 1, c - 1)),
                    before: show(&before, &shared),
                    after: show_value(&new),
                });
                if before.f.is_some() {
                    self.formulas_changed = true;
                }
            }
            Op::SetFormula { cell, formula } => {
                let f = formula.trim().trim_start_matches('=').trim().to_string();
                if f.is_empty() {
                    return Err(invalid(format!("{cell}: the formula is empty")));
                }
                if f.chars().count() > 8192 {
                    return Err(invalid(format!(
                        "{cell}: the formula is longer than 8192 characters"
                    )));
                }
                let (sheet, (r, c)) = self.cell_target(cell)?;
                let (name, part) = self.sheet_part(sheet.as_deref())?;
                self.load(pkg, &part)?;
                let shared = self.shared.clone();
                let sh = self.loaded.get_mut(&part).expect("loaded");
                let before = sh.put(r, c, |old| cell_xml(r, c, old, &New::Formula(&f)))?;
                changes.push(Change {
                    locator: format!("{name}!{}", crate::cell_name(r - 1, c - 1)),
                    before: show(&before, &shared),
                    after: format!("={f}"),
                });
                self.formulas_changed = true;
            }
            Op::InsertRows { sheet, at, count } | Op::DeleteRows { sheet, at, count } => {
                let insert = matches!(op, Op::InsertRows { .. });
                if *at < 1 || *at > MAX_ROW {
                    return Err(invalid(format!("row {at} is out of range 1..{MAX_ROW}")));
                }
                if *count < 1 || *count > MAX_ROWS {
                    return Err(invalid(format!("count must be 1..{MAX_ROWS}")));
                }
                let row_op = if insert {
                    RowOp::Insert {
                        at: *at,
                        count: *count,
                    }
                } else {
                    RowOp::Delete {
                        at: *at,
                        count: *count,
                    }
                };
                self.rows(pkg, sheet.as_deref(), row_op, changes)?;
            }
            _ => return Err(invalid("this operation is not available for spreadsheets")),
        }
        Ok(())
    }

    fn cell_target(&self, cell: &str) -> Result<(Option<String>, (u32, u32))> {
        let (sheet, addr) = split_cell(cell);
        let (r0, c0) = crate::parse_cell(&addr).ok_or_else(|| {
            invalid(format!(
                "«{cell}» is not a cell address like Лист1!B3 (sheet optional for the first sheet)"
            ))
        })?;
        if r0 + 1 > MAX_ROW || c0 >= 16_384 {
            return Err(invalid(format!("{cell} is outside the sheet")));
        }
        Ok((sheet, (r0 + 1, c0 + 1)))
    }

    fn rows(
        &mut self,
        pkg: &mut Package,
        sheet: Option<&str>,
        op: RowOp,
        changes: &mut Vec<Change>,
    ) -> Result<()> {
        let (name, part) = self.sheet_part(sheet)?;
        // what we cannot shift yet
        for n in pkg.names() {
            let dependent = n.starts_with("xl/charts/")
                || n.starts_with("xl/tables/")
                || n.starts_with("xl/pivotCache/")
                || n.starts_with("xl/pivotTables/");
            if dependent
                && n.ends_with(".xml")
                && let Some(x) = pkg.part(&n)?
                && (x.contains(&format!("{name}!"))
                    || x.contains(&format!("'{}'!", name.replace('\'', "''")))
                    || x.contains(&format!("sheet=\"{}\"", esc(&name))))
            {
                return Err(invalid(format!(
                    "rows of «{name}» cannot be inserted or deleted yet: {n} refers to the sheet (charts, tables and pivot tables are not shifted); change cells instead"
                )));
            }
        }
        self.load(pkg, &part)?;
        {
            let sh = &self.loaded[&part];
            if sh.tail.contains("tableParts") && sh.tail.contains("tablePart ") {
                return Err(invalid(format!(
                    "rows of «{name}» cannot be inserted or deleted yet: the sheet has a table"
                )));
            }
            if let RowOp::Insert { count, .. } = op
                && sh.rows.last().is_some_and(|r| r.r + count > MAX_ROW)
            {
                return Err(invalid("the sheet has no room for the new rows"));
            }
        }
        let shared = self.shared.clone();
        // 1. this sheet: drop or renumber rows
        {
            let sh = self.loaded.get_mut(&part).expect("loaded");
            let mut kept = Vec::with_capacity(sh.rows.len());
            for mut row in std::mem::take(&mut sh.rows) {
                match op.row(row.r) {
                    None => {
                        let text = row
                            .cells
                            .iter()
                            .map(|c| {
                                let facts = facts(&c.raw);
                                format!(
                                    "{}: {}",
                                    crate::cell_name(row.r - 1, c.col - 1),
                                    show(&facts, &shared)
                                )
                            })
                            .filter(|s| !s.ends_with(": "))
                            .collect::<Vec<_>>()
                            .join(" | ");
                        changes.push(Change {
                            locator: format!("{name}!{}:{}", row.r, row.r),
                            before: text,
                            after: String::new(),
                        });
                        sh.dirty = true;
                    }
                    Some(n) if n != row.r => {
                        row.touch();
                        row.open = set_attr(&row.open, "r", &n.to_string());
                        for c in row.cells.iter_mut() {
                            let first_end = c.raw.find('>').map(|i| i + 1).unwrap_or(c.raw.len());
                            let tag = set_attr(
                                &c.raw[..first_end],
                                "r",
                                &crate::cell_name(n - 1, c.col - 1),
                            );
                            c.raw = format!("{tag}{}", &c.raw[first_end..]);
                        }
                        row.r = n;
                        kept.push(row);
                        sh.dirty = true;
                    }
                    Some(_) => kept.push(row),
                }
            }
            sh.rows = kept;
            if let RowOp::Insert { at, count } = op {
                changes.push(Change {
                    locator: format!("{name}!{at}:{}", at + count - 1),
                    before: String::new(),
                    after: format!("+{count} empty row(s)"),
                });
                sh.dirty = true;
            }
        }
        // 2. formulas on every sheet
        let parts: Vec<(String, String)> = self
            .sheets
            .iter()
            .map(|s| (s.name.clone(), s.part.clone()))
            .collect();
        for (sname, spart) in &parts {
            self.load(pkg, spart)?;
            let on_sheet = *spart == part;
            let scope = Scope {
                sheet: &name,
                on_sheet,
            };
            let sh = self.loaded.get_mut(spart).expect("loaded");
            for row in sh.rows.iter_mut() {
                for ci in 0..row.cells.len() {
                    let raw = row.cells[ci].raw.clone();
                    let Some(new) = shift_cell_formula(&raw, &scope, op, on_sheet)? else {
                        continue;
                    };
                    let before = facts(&raw);
                    let after = facts(&new);
                    if before.f != after.f {
                        changes.push(Change {
                            locator: format!(
                                "{sname}!{}",
                                crate::cell_name(row.r - 1, row.cells[ci].col - 1)
                            ),
                            before: show(&before, &shared),
                            after: show(&after, &shared),
                        });
                    }
                    row.touch();
                    row.cells[ci].raw = new;
                    sh.dirty = true;
                    self.formulas_changed = true;
                }
            }
        }
        // 3. ranges after sheetData and the dimension before it
        {
            let sh = self.loaded.get_mut(&part).expect("loaded");
            let tail = shift_tail(&sh.tail, op, &name)?;
            if tail != sh.tail {
                sh.tail = tail;
                sh.dirty = true;
            }
            let head = shift_dimension(&sh.head, op)?;
            if head != sh.head {
                sh.head = head;
                sh.dirty = true;
            }
        }
        // 4. defined names
        let wb = pkg.require("xl/workbook.xml")?;
        let mut edits = Vec::new();
        for e in elements(&wb, "xl/workbook.xml")? {
            if e.local == "definedName" && !e.empty {
                let text = inner(&wb, &e);
                let new = formula::shift(
                    &text,
                    &Scope {
                        sheet: &name,
                        on_sheet: false,
                    },
                    op,
                );
                if new != text {
                    let close = wb[e.tag_end..e.end].rfind("</").unwrap_or(0) + e.tag_end;
                    edits.push((e.tag_end, close, esc(&new)));
                    let dn = get_attr(&wb[e.start..e.tag_end], "name").unwrap_or_default();
                    changes.push(Change {
                        locator: dn,
                        before: format!("={text}"),
                        after: format!("={new}"),
                    });
                }
            }
        }
        if !edits.is_empty() {
            pkg.set("xl/workbook.xml", splice(&wb, edits)?)?;
        }
        Ok(())
    }

    /// Write changed sheets, the recalculation flag, and drop the calculation chain.
    pub fn finish(self, pkg: &mut Package) -> Result<()> {
        let mut any = false;
        for (part, sh) in &self.loaded {
            if sh.dirty {
                pkg.set(part, sh.serialize())?;
                any = true;
            }
        }
        if !any {
            return Ok(());
        }
        if self.formulas_changed {
            let wb = pkg.require("xl/workbook.xml")?;
            pkg.set("xl/workbook.xml", full_calc(&wb)?)?;
        }
        if pkg.part("xl/calcChain.xml")?.is_some() {
            pkg.remove("xl/calcChain.xml");
            if let Some(r) = pkg.part("xl/_rels/workbook.xml.rels")? {
                let edits: Vec<_> = elements(&r, "workbook.xml.rels")?
                    .into_iter()
                    .filter(|e| {
                        e.local == "Relationship"
                            && get_attr(&r[e.start..e.tag_end], "Target")
                                .is_some_and(|t| t.ends_with("calcChain.xml"))
                    })
                    .map(|e| (e.start, e.end, String::new()))
                    .collect();
                pkg.set("xl/_rels/workbook.xml.rels", splice(&r, edits)?)?;
            }
            if let Some(ct) = pkg.part("[Content_Types].xml")? {
                let edits: Vec<_> = elements(&ct, "[Content_Types].xml")?
                    .into_iter()
                    .filter(|e| {
                        e.local == "Override"
                            && get_attr(&ct[e.start..e.tag_end], "PartName")
                                .is_some_and(|t| t.ends_with("calcChain.xml"))
                    })
                    .map(|e| (e.start, e.end, String::new()))
                    .collect();
                pkg.set("[Content_Types].xml", splice(&ct, edits)?)?;
            }
        }
        Ok(())
    }
}

/// Attribute by local name (`r:id` → `id`).
fn attr_local(tag: &str, local: &str) -> Option<String> {
    let b = tag.find(|c: char| c.is_whitespace())?;
    for piece in tag[b..].split('"').collect::<Vec<_>>().chunks(2) {
        if let [k, v] = piece {
            let k = k.trim().trim_end_matches('=').trim();
            if k == local || k.ends_with(&format!(":{local}")) {
                return Some(xml::unescape(v));
            }
        }
    }
    None
}

fn rels(pkg: &mut Package, name: &str) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    let Some(x) = pkg.part(name)? else {
        return Ok(out);
    };
    for e in elements(&x, name)? {
        if e.local == "Relationship" {
            let tag = &x[e.start..e.tag_end];
            if let (Some(id), Some(t)) = (get_attr(tag, "Id"), get_attr(tag, "Target")) {
                out.insert(id, t);
            }
        }
    }
    Ok(out)
}

fn shared_strings(x: &str) -> Result<Vec<String>> {
    let els = elements(x, "xl/sharedStrings.xml")?;
    let mut out = Vec::new();
    for (i, e) in els.iter().enumerate() {
        if e.local != "si" {
            continue;
        }
        let mut s = String::new();
        for t in els[i + 1..].iter().take_while(|t| t.start < e.end) {
            // text runs, not phonetic hints
            if t.local == "t" && !in_rph(&els, t) {
                s.push_str(&inner(x, t));
            }
        }
        out.push(s);
    }
    Ok(out)
}

fn in_rph(els: &[Elem], t: &Elem) -> bool {
    els.iter()
        .any(|p| p.local == "rPh" && p.start < t.start && t.end <= p.end)
}

/// `Лист1!B3`, `'Q 4'!B3`, `B3` → (sheet, address).
fn split_cell(s: &str) -> (Option<String>, String) {
    let s = s.trim();
    match s.rsplit_once('!') {
        Some((sheet, addr)) => {
            let sheet = sheet
                .strip_prefix('\'')
                .and_then(|x| x.strip_suffix('\''))
                .map(|x| x.replace("''", "'"))
                .unwrap_or_else(|| sheet.to_string());
            (Some(sheet), addr.trim().to_string())
        }
        None => (None, s.to_string()),
    }
}

fn parse_sheet(xml: &str, part: &str) -> Result<Sheet> {
    let els = elements(xml, part)?;
    let sd = els
        .iter()
        .find(|e| e.local == "sheetData")
        .ok_or_else(|| invalid(format!("{part} has no sheetData")))?;
    let prefix = prefix_of(&xml[sd.start..sd.tag_end]);
    if sd.empty {
        return Ok(Sheet {
            head: format!("{}<{prefix}sheetData>", &xml[..sd.start]),
            rows: vec![],
            tail: format!("</{prefix}sheetData>{}", &xml[sd.end..]),
            prefix,
            dirty: false,
        });
    }
    let mut rows = Vec::new();
    let mut last_end = sd.tag_end;
    let mut prev_r = 0u32;
    let row_depth = sd.depth + 1;
    let mut i = 0;
    while i < els.len() {
        let e = &els[i];
        if e.start < sd.tag_end || e.end > sd.end || e.depth != row_depth || e.local != "row" {
            i += 1;
            continue;
        }
        let open = xml[e.start..e.tag_end].to_string();
        let r = get_attr(&open, "r")
            .and_then(|v| v.parse().ok())
            .unwrap_or(prev_r + 1);
        prev_r = r;
        let mut cells = Vec::new();
        let mut cell_end = e.tag_end;
        let mut prev_c = 0u32;
        let mut j = i + 1;
        while j < els.len() && els[j].start < e.end {
            let c = &els[j];
            if c.depth == row_depth + 1 && c.local == "c" {
                let raw = xml[c.start..c.end].to_string();
                let col = get_attr(&xml[c.start..c.tag_end], "r")
                    .and_then(|a| crate::parse_cell(&a))
                    .map(|(_, c)| c + 1)
                    .unwrap_or(prev_c + 1);
                prev_c = col;
                cells.push(CellX {
                    col,
                    gap: xml[cell_end..c.start].to_string(),
                    raw,
                });
                cell_end = c.end;
            }
            j += 1;
        }
        let inner_tail = if e.empty {
            String::new()
        } else {
            let close = xml[e.tag_end..e.end].rfind("</").unwrap_or(0) + e.tag_end;
            xml[cell_end.max(e.tag_end)..close].to_string()
        };
        rows.push(Row {
            r,
            gap: xml[last_end..e.start].to_string(),
            open,
            cells,
            raw: Some(xml[e.start..e.end].to_string()),
            inner_tail,
        });
        last_end = e.end;
        i = j;
    }
    let close = xml[sd.tag_end..sd.end].rfind("</").unwrap_or(0) + sd.tag_end;
    Ok(Sheet {
        head: xml[..sd.tag_end].to_string(),
        tail: format!("{}{}", &xml[last_end..close], &xml[close..]),
        rows,
        prefix,
        dirty: false,
    })
}

impl Row {
    fn touch(&mut self) {
        if self.raw.take().is_some() && self.open.ends_with("/>") {
            self.open = format!("{}>", self.open[..self.open.len() - 2].trim_end());
        }
    }
}

impl Sheet {
    fn serialize(&self) -> String {
        let mut out = self.head.clone();
        for row in &self.rows {
            out.push_str(&row.gap);
            match &row.raw {
                Some(raw) => out.push_str(raw),
                None => {
                    out.push_str(&row.open);
                    for c in &row.cells {
                        out.push_str(&c.gap);
                        out.push_str(&c.raw);
                    }
                    out.push_str(&row.inner_tail);
                    out.push_str(&format!("</{}row>", self.prefix));
                }
            }
        }
        out.push_str(&self.tail);
        out
    }

    /// Replace (or create) cell (r, c) with `make(old facts)`; returns the old facts.
    fn put(
        &mut self,
        r: u32,
        c: u32,
        make: impl FnOnce(&CellFacts) -> Result<String>,
    ) -> Result<CellFacts> {
        let prefix = self.prefix.clone();
        let idx = match self.rows.binary_search_by_key(&r, |row| row.r) {
            Ok(i) => i,
            Err(i) => {
                self.rows.insert(
                    i,
                    Row {
                        r,
                        gap: String::new(),
                        open: format!("<{prefix}row r=\"{r}\">"),
                        cells: vec![],
                        raw: None,
                        inner_tail: String::new(),
                    },
                );
                i
            }
        };
        let row = &mut self.rows[idx];
        row.touch();
        self.dirty = true;
        match row.cells.binary_search_by_key(&c, |x| x.col) {
            Ok(i) => {
                let old = facts(&row.cells[i].raw);
                if let Some(k) = old.f_kind.as_deref()
                    && (k == "array" || k == "dataTable" || (k == "shared" && old.f_ref.is_some()))
                {
                    return Err(invalid(format!(
                        "{} holds an {} formula that other cells depend on; edit it in Excel",
                        crate::cell_name(r - 1, c - 1),
                        if k == "shared" { "shared" } else { k }
                    )));
                }
                let mut raw = make(&old)?;
                if !prefix.is_empty() {
                    raw = add_prefix(&raw, &prefix);
                }
                row.cells[i].raw = raw;
                Ok(old)
            }
            Err(i) => {
                // a new cell takes the row's or the column's format, as in Excel
                let row_style = (get_attr(&row.open, "customFormat").as_deref() == Some("1"))
                    .then(|| get_attr(&row.open, "s"))
                    .flatten();
                let old = CellFacts {
                    s: row_style.or_else(|| col_style(&self.head, c)),
                    ..CellFacts::default()
                };
                let mut raw = make(&old)?;
                if !prefix.is_empty() {
                    raw = add_prefix(&raw, &prefix);
                }
                row.cells.insert(
                    i,
                    CellX {
                        col: c,
                        gap: String::new(),
                        raw,
                    },
                );
                Ok(old)
            }
        }
    }
}

/// Style of column `c` (1-based) from `<cols>` before sheetData.
fn col_style(head: &str, c: u32) -> Option<String> {
    let els = elements(head, "worksheet").ok()?;
    els.iter().filter(|e| e.local == "col").find_map(|e| {
        let tag = &head[e.start..e.tag_end];
        let min: u32 = get_attr(tag, "min")?.parse().ok()?;
        let max: u32 = get_attr(tag, "max")?.parse().ok()?;
        (min <= c && c <= max)
            .then(|| get_attr(tag, "style"))
            .flatten()
    })
}

/// Add a namespace prefix to the unprefixed element names we generate.
fn add_prefix(raw: &str, p: &str) -> String {
    let mut out = String::new();
    let mut rest = raw;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        if let Some(a) = after.strip_prefix('/') {
            out.push_str("</");
            out.push_str(p);
            rest = a;
        } else {
            out.push('<');
            out.push_str(p);
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn facts(raw: &str) -> CellFacts {
    let mut f = CellFacts::default();
    let Ok(els) = elements(raw, "cell") else {
        return f;
    };
    let Some(c) = els.first() else { return f };
    let tag = &raw[c.start..c.tag_end];
    f.t = get_attr(tag, "t");
    f.s = get_attr(tag, "s");
    let mut inline = String::new();
    let mut has_inline = false;
    for e in &els[1..] {
        match e.local.as_str() {
            "f" => {
                let ft = &raw[e.start..e.tag_end];
                f.f_kind = get_attr(ft, "t");
                f.f_ref = get_attr(ft, "ref");
                f.f = Some(inner(raw, e));
            }
            "v" => f.v = Some(inner(raw, e)),
            "t" => {
                has_inline = true;
                inline.push_str(&inner(raw, e));
            }
            _ => {}
        }
    }
    if has_inline {
        f.inline = Some(inline);
    }
    f
}

/// What a user sees in the diff: `=formula`, the text or number, or empty.
fn show(f: &CellFacts, shared: &[String]) -> String {
    if let Some(fm) = &f.f {
        if fm.is_empty() {
            return "=(shared formula)".into();
        }
        return format!("={fm}");
    }
    match f.t.as_deref() {
        Some("s") => {
            f.v.as_deref()
                .and_then(|v| v.trim().parse::<usize>().ok())
                .and_then(|i| shared.get(i).cloned())
                .unwrap_or_default()
        }
        Some("inlineStr") => f.inline.clone().unwrap_or_default(),
        Some("b") => match f.v.as_deref() {
            Some("1") => "TRUE".into(),
            Some(_) => "FALSE".into(),
            None => String::new(),
        },
        _ => f.v.clone().unwrap_or_default(),
    }
}

fn show_value(v: &CellValue) -> String {
    match v {
        CellValue::Bool(b) => (if *b { "TRUE" } else { "FALSE" }).into(),
        CellValue::Number(n) => fmt_num(*n),
        CellValue::Text(t) => t.clone(),
    }
}

fn fmt_num(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

enum New<'a> {
    Value(&'a CellValue),
    Formula(&'a str),
}

fn cell_xml(r: u32, c: u32, old: &CellFacts, new: &New) -> Result<String> {
    let addr = crate::cell_name(r - 1, c - 1);
    let s = old
        .s
        .as_ref()
        .map(|s| format!(" s=\"{}\"", esc(s)))
        .unwrap_or_default();
    Ok(match new {
        New::Value(CellValue::Number(n)) => {
            format!("<c r=\"{addr}\"{s}><v>{}</v></c>", fmt_num(*n))
        }
        New::Value(CellValue::Bool(b)) => {
            format!("<c r=\"{addr}\"{s} t=\"b\"><v>{}</v></c>", u8::from(*b))
        }
        New::Value(CellValue::Text(t)) if t.is_empty() => format!("<c r=\"{addr}\"{s}/>"),
        New::Value(CellValue::Text(t)) => format!(
            "<c r=\"{addr}\"{s} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>",
            esc(t)
        ),
        New::Formula(f) => format!("<c r=\"{addr}\"{s}><f>{}</f></c>", esc(f)),
    })
}

/// The cell with its formula (and a shared formula's `ref`) shifted, or `None` if unchanged.
fn shift_cell_formula(
    raw: &str,
    scope: &Scope,
    op: RowOp,
    on_sheet: bool,
) -> Result<Option<String>> {
    if !raw.contains("<f") && !raw.contains(":f") {
        return Ok(None);
    }
    let els = elements(raw, "cell")?;
    let Some(f) = els.iter().find(|e| e.local == "f") else {
        return Ok(None);
    };
    let mut edits = Vec::new();
    let tag = &raw[f.start..f.tag_end];
    let mut new_tag = tag.to_string();
    if on_sheet && let Some(r) = get_attr(tag, "ref") {
        match formula::shift_sqref(&r, op) {
            Some(n) if n != r => new_tag = set_attr(tag, "ref", &n),
            Some(_) => {}
            None => {
                return Err(invalid(
                    "the deleted rows hold the whole range of a shared or array formula; edit it in Excel",
                ));
            }
        }
    }
    if new_tag != tag {
        edits.push((f.start, f.tag_end, new_tag));
    }
    if !f.empty {
        let text = inner(raw, f);
        let new = formula::shift(&text, scope, op);
        if new != text {
            let close = raw[f.tag_end..f.end].rfind("</").unwrap_or(0) + f.tag_end;
            edits.push((f.tag_end, close, esc(&new)));
        }
    }
    if edits.is_empty() {
        return Ok(None);
    }
    // a cached value of a changed formula is stale: keep it (Excel recalculates on load)
    Ok(Some(splice(raw, edits)?))
}

/// Shift ranges after sheetData: merged cells, conditional formatting, data validation,
/// hyperlinks (and their formulas).
fn shift_tail(tail: &str, op: RowOp, sheet: &str) -> Result<String> {
    // the tail starts with `</sheetData>`; `elements` tolerates unmatched end tags
    let els = elements(tail, "worksheet")?;
    let mut edits = Vec::new();
    for e in &els {
        let tag = &tail[e.start..e.tag_end];
        let attr = match e.local.as_str() {
            "mergeCell" | "hyperlink" => "ref",
            "conditionalFormatting" | "dataValidation" | "protectedRange" => "sqref",
            "formula" | "formula1" | "formula2" if !e.empty => {
                let text = inner(tail, e);
                let new = formula::shift(
                    &text,
                    &Scope {
                        sheet,
                        on_sheet: true,
                    },
                    op,
                );
                if new != text {
                    let close = tail[e.tag_end..e.end].rfind("</").unwrap_or(0) + e.tag_end;
                    edits.push((e.tag_end, close, esc(&new)));
                }
                continue;
            }
            _ => continue,
        };
        let Some(v) = get_attr(tag, attr) else {
            continue;
        };
        match formula::shift_sqref(&v, op) {
            Some(n) if n != v => edits.push((e.start, e.tag_end, set_attr(tag, attr, &n))),
            Some(_) => {}
            None => {
                return Err(invalid(format!(
                    "the deleted rows hold the whole of {} {v}; delete fewer rows or change cells instead",
                    match e.local.as_str() {
                        "mergeCell" => "the merged range",
                        "hyperlink" => "the hyperlink at",
                        "conditionalFormatting" => "the conditional formatting range",
                        _ => "the range",
                    }
                )));
            }
        }
    }
    splice(tail, edits)
}

fn shift_dimension(head: &str, op: RowOp) -> Result<String> {
    let Some(i) = head.find("dimension ") else {
        return Ok(head.to_string());
    };
    let start = head[..i].rfind('<').unwrap_or(i);
    let end = head[i..].find('>').map(|e| i + e + 1).unwrap_or(head.len());
    let tag = &head[start..end];
    let Some(v) = get_attr(tag, "ref") else {
        return Ok(head.to_string());
    };
    let new = match op {
        // the used range grows by the inserted rows when it reaches them
        RowOp::Insert { .. } | RowOp::Delete { .. } => formula::shift_sqref(&v, op),
    };
    Ok(match new {
        Some(n) if n != v => format!(
            "{}{}{}",
            &head[..start],
            set_attr(tag, "ref", &n),
            &head[end..]
        ),
        _ => head.to_string(),
    })
}

/// Set `fullCalcOnLoad="1"` on `calcPr`, adding the element at its schema position if needed.
fn full_calc(wb: &str) -> Result<String> {
    let els = elements(wb, "xl/workbook.xml")?;
    if let Some(e) = els.iter().find(|e| e.local == "calcPr") {
        let tag = &wb[e.start..e.tag_end];
        if get_attr(tag, "fullCalcOnLoad").as_deref() == Some("1") {
            return Ok(wb.to_string());
        }
        return splice(
            wb,
            vec![(e.start, e.tag_end, set_attr(tag, "fullCalcOnLoad", "1"))],
        );
    }
    let root = els
        .first()
        .ok_or_else(|| invalid("xl/workbook.xml is empty"))?;
    let p = prefix_of(&wb[root.start..root.tag_end]);
    const AFTER: &[&str] = &[
        "oleSize",
        "customWorkbookViews",
        "pivotCaches",
        "smartTagPr",
        "smartTagTypes",
        "webPublishing",
        "fileRecoveryPr",
        "webPublishObjects",
        "extLst",
    ];
    let at = els
        .iter()
        .find(|e| e.depth == 1 && AFTER.contains(&e.local.as_str()))
        .map(|e| e.start)
        .unwrap_or_else(|| wb[..root.end].rfind("</").unwrap_or(root.end));
    splice(
        wb,
        vec![(at, at, format!("<{p}calcPr fullCalcOnLoad=\"1\"/>"))],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_cells_take_the_row_or_column_format() {
        let xml = r#"<worksheet><cols><col min="2" max="3" style="5"/></cols><sheetData><row r="1" s="7" customFormat="1"><c r="A1"><v>1</v></c></row></sheetData></worksheet>"#;
        let mut sh = parse_sheet(xml, "s").unwrap();
        sh.put(1, 2, |o| {
            cell_xml(1, 2, o, &New::Value(&CellValue::Number(2.0)))
        })
        .unwrap();
        sh.put(2, 3, |o| {
            cell_xml(2, 3, o, &New::Value(&CellValue::Number(3.0)))
        })
        .unwrap();
        sh.put(2, 4, |o| {
            cell_xml(2, 4, o, &New::Value(&CellValue::Number(4.0)))
        })
        .unwrap();
        let out = sh.serialize();
        assert!(out.contains(r#"<c r="B1" s="7"><v>2</v></c>"#), "{out}");
        assert!(
            out.contains(r#"<c r="C2" s="5"><v>3</v></c><c r="D2"><v>4</v></c>"#),
            "{out}"
        );
    }
}
