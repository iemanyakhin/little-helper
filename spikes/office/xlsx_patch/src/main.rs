//! Spike: surgical XLSX patching + locator-based reading.
//!
//! xlsx_patch patch  <in.xlsx> <out.xlsx> <Sheet> <CELL>=<value|=formula> ...
//! xlsx_patch verify <a.xlsx> <b.xlsx>        # per-entry diff (CRC + compressed bytes)
//! xlsx_patch read   <in.xlsx> [block_rows]   # calamine units with locators
//!
//! Only the target sheet XML and xl/workbook.xml (fullCalcOnLoad) are rewritten;
//! every other zip entry is copied with `raw_copy_file` (compressed bytes untouched).
//! If a formula cell is overwritten and xl/calcChain.xml exists, calcChain is dropped
//! (plus its rel and content-type override) so Excel rebuilds it.

use anyhow::{anyhow, bail, Context, Result};
use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{Read, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

#[derive(Clone, Debug)]
enum Edit {
    Number(f64),
    Formula(String),
}

fn col_to_num(s: &str) -> u32 {
    s.bytes().fold(0, |a, b| a * 26 + (b.to_ascii_uppercase() - b'A' + 1) as u32)
}
fn num_to_col(mut n: u32) -> String {
    let mut s = Vec::new();
    while n > 0 {
        let r = (n - 1) % 26;
        s.push(b'A' + r as u8);
        n = (n - 1) / 26;
    }
    s.reverse();
    String::from_utf8(s).unwrap()
}
/// "B10" -> (row 10, col 2)
fn parse_ref(r: &str) -> Result<(u32, u32)> {
    let i = r.find(|c: char| c.is_ascii_digit()).ok_or_else(|| anyhow!("bad ref {r}"))?;
    Ok((r[i..].parse()?, col_to_num(&r[..i])))
}

fn attr(e: &BytesStart, name: &[u8]) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.as_ref() == name)
        .map(|a| String::from_utf8_lossy(&a.value).into_owned())
}

fn read_entry(z: &mut ZipArchive<File>, name: &str) -> Result<Vec<u8>> {
    let mut f = z.by_name(name).with_context(|| format!("missing {name}"))?;
    let mut v = Vec::new();
    f.read_to_end(&mut v)?;
    Ok(v)
}

/// Resolve a sheet name to its part path via workbook.xml + workbook.xml.rels.
fn sheet_path(z: &mut ZipArchive<File>, sheet: &str) -> Result<String> {
    let wb = read_entry(z, "xl/workbook.xml")?;
    let mut rid = None;
    let mut rd = Reader::from_reader(&wb[..]);
    let mut buf = Vec::new();
    loop {
        match rd.read_event_into(&mut buf)? {
            Event::Empty(e) | Event::Start(e) if e.local_name().as_ref() == b"sheet" => {
                let name = e
                    .attributes()
                    .flatten()
                    .find(|a| a.key.as_ref() == b"name")
                    .map(|a| quick_xml::escape::unescape(&String::from_utf8_lossy(&a.value)).unwrap().into_owned());
                if name.as_deref() == Some(sheet) {
                    rid = e
                        .attributes()
                        .flatten()
                        .find(|a| a.key.local_name().as_ref() == b"id")
                        .map(|a| String::from_utf8_lossy(&a.value).into_owned());
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    let rid = rid.ok_or_else(|| anyhow!("sheet {sheet} not found"))?;
    let rels = read_entry(z, "xl/_rels/workbook.xml.rels")?;
    let mut rd = Reader::from_reader(&rels[..]);
    loop {
        match rd.read_event_into(&mut buf)? {
            Event::Empty(e) | Event::Start(e) if e.local_name().as_ref() == b"Relationship" => {
                if attr(&e, b"Id").as_deref() == Some(&rid) {
                    let t = attr(&e, b"Target").unwrap();
                    let t = t.trim_start_matches('/');
                    return Ok(if t.starts_with("xl/") { t.to_string() } else { format!("xl/{t}") });
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    bail!("rel {rid} not found")
}

fn write_cell<W: Write>(w: &mut Writer<W>, row: u32, col: u32, style: Option<&str>, e: &Edit) -> Result<()> {
    let r = format!("{}{}", num_to_col(col), row);
    let mut c = BytesStart::new("c");
    c.push_attribute(("r", r.as_str()));
    if let Some(s) = style {
        c.push_attribute(("s", s));
    }
    w.write_event(Event::Start(c))?;
    match e {
        Edit::Number(n) => {
            w.write_event(Event::Start(BytesStart::new("v")))?;
            w.write_event(Event::Text(BytesText::new(&n.to_string())))?;
            w.write_event(Event::End(BytesEnd::new("v")))?;
        }
        Edit::Formula(f) => {
            // No cached <v>: consumers recalc (fullCalcOnLoad) — LibreOffice does on load.
            w.write_event(Event::Start(BytesStart::new("f")))?;
            w.write_event(Event::Text(BytesText::new(f)))?;
            w.write_event(Event::End(BytesEnd::new("f")))?;
        }
    }
    w.write_event(Event::End(BytesEnd::new("c")))?;
    Ok(())
}

fn write_new_row<W: Write>(w: &mut Writer<W>, row: u32, cells: &BTreeMap<u32, Edit>) -> Result<()> {
    let mut r = BytesStart::new("row");
    r.push_attribute(("r", row.to_string().as_str()));
    w.write_event(Event::Start(r))?;
    for (c, e) in cells {
        write_cell(w, row, *c, None, e)?;
    }
    w.write_event(Event::End(BytesEnd::new("row")))?;
    Ok(())
}

/// Streaming rewrite of a worksheet: untouched events are re-emitted verbatim.
/// Returns (new xml, whether a formula cell was overwritten).
fn patch_sheet(xml: &[u8], edits: &BTreeMap<u32, BTreeMap<u32, Edit>>) -> Result<(Vec<u8>, bool)> {
    let mut rd = Reader::from_reader(xml);
    rd.config_mut().trim_text(false);
    let mut w = Writer::new(Vec::with_capacity(xml.len() + 256));
    let mut pending_rows = edits.clone(); // rows not yet emitted
    let mut row_pending: BTreeMap<u32, Edit> = BTreeMap::new();
    let mut cur_row = 0u32;
    let mut in_sheet_data = false;
    let mut skip_depth = 0usize; // >0 while skipping an original <c>
    let mut overwrote_formula = false;
    let mut buf = Vec::new();

    macro_rules! flush_rows_before {
        ($limit:expr) => {
            let keys: Vec<u32> = pending_rows.range(..$limit).map(|(k, _)| *k).collect();
            for k in keys {
                let cells = pending_rows.remove(&k).unwrap();
                write_new_row(&mut w, k, &cells)?;
            }
        };
    }
    macro_rules! flush_cells_before {
        ($limit:expr) => {
            let keys: Vec<u32> = row_pending.range(..$limit).map(|(k, _)| *k).collect();
            for k in keys {
                let e = row_pending.remove(&k).unwrap();
                write_cell(&mut w, cur_row, k, None, &e)?;
            }
        };
    }

    loop {
        let ev = rd.read_event_into(&mut buf)?;
        if skip_depth > 0 {
            match &ev {
                Event::Start(e) => {
                    if e.local_name().as_ref() == b"f" {
                        overwrote_formula = true;
                    }
                    skip_depth += 1
                }
                Event::Empty(e) if e.local_name().as_ref() == b"f" => overwrote_formula = true,
                Event::End(_) => skip_depth -= 1,
                _ => {}
            }
            buf.clear();
            continue;
        }
        match ev {
            Event::Start(ref e) if e.local_name().as_ref() == b"sheetData" => {
                in_sheet_data = true;
                w.write_event(ev.borrow())?;
            }
            Event::Empty(ref e) if e.local_name().as_ref() == b"sheetData" => {
                w.write_event(Event::Start(e.to_owned()))?;
                flush_rows_before!(u32::MAX);
                w.write_event(Event::End(BytesEnd::new("sheetData")))?;
            }
            Event::End(ref e) if e.local_name().as_ref() == b"sheetData" => {
                flush_rows_before!(u32::MAX);
                in_sheet_data = false;
                w.write_event(ev.borrow())?;
            }
            Event::Start(ref e) | Event::Empty(ref e)
                if in_sheet_data && e.local_name().as_ref() == b"row" =>
            {
                let r: u32 = attr(e, b"r").ok_or_else(|| anyhow!("row without r"))?.parse()?;
                flush_rows_before!(r);
                cur_row = r;
                row_pending = pending_rows.remove(&r).unwrap_or_default();
                let empty = matches!(ev, Event::Empty(_));
                if empty && !row_pending.is_empty() {
                    w.write_event(Event::Start(e.to_owned()))?;
                    flush_cells_before!(u32::MAX);
                    w.write_event(Event::End(BytesEnd::new("row")))?;
                } else {
                    w.write_event(ev.borrow())?;
                }
            }
            Event::End(ref e) if in_sheet_data && e.local_name().as_ref() == b"row" => {
                flush_cells_before!(u32::MAX);
                w.write_event(ev.borrow())?;
            }
            Event::Start(ref e) | Event::Empty(ref e)
                if in_sheet_data && e.local_name().as_ref() == b"c" =>
            {
                let (_, col) = parse_ref(&attr(e, b"r").ok_or_else(|| anyhow!("cell without r"))?)?;
                flush_cells_before!(col);
                if let Some(edit) = row_pending.remove(&col) {
                    let style = attr(e, b"s");
                    write_cell(&mut w, cur_row, col, style.as_deref(), &edit)?;
                    if matches!(ev, Event::Start(_)) {
                        skip_depth = 1;
                    }
                } else {
                    w.write_event(ev.borrow())?;
                }
            }
            Event::Eof => break,
            _ => w.write_event(ev.borrow())?,
        }
        buf.clear();
    }
    if !pending_rows.is_empty() {
        bail!("sheetData not found");
    }
    Ok((w.into_inner(), overwrote_formula))
}

/// Set <calcPr fullCalcOnLoad="1"/> in workbook.xml (insert calcPr if absent).
fn patch_workbook(xml: &[u8]) -> Result<Vec<u8>> {
    let mut rd = Reader::from_reader(xml);
    rd.config_mut().trim_text(false);
    let mut w = Writer::new(Vec::with_capacity(xml.len() + 64));
    let mut buf = Vec::new();
    // If calcPr exists anywhere, only patch it in place; insertion branches stay off.
    let mut done = xml.windows(6).any(|w| w == b"calcPr");
    let calc = || {
        let mut c = BytesStart::new("calcPr");
        c.push_attribute(("fullCalcOnLoad", "1"));
        c
    };
    loop {
        let ev = rd.read_event_into(&mut buf)?;
        match ev {
            Event::Empty(ref e) | Event::Start(ref e) if e.local_name().as_ref() == b"calcPr" => {
                let mut n = BytesStart::new(String::from_utf8_lossy(e.name().as_ref()).into_owned());
                for a in e.attributes().flatten() {
                    if a.key.as_ref() != b"fullCalcOnLoad" {
                        n.push_attribute(a);
                    }
                }
                n.push_attribute(("fullCalcOnLoad", "1"));
                done = true;
                w.write_event(if matches!(ev, Event::Empty(_)) { Event::Empty(n) } else { Event::Start(n) })?;
            }
            // calcPr must follow definedNames/sheets and precede oleSize, customWorkbookViews, ...
            Event::End(ref e) if !done && e.local_name().as_ref() == b"definedNames" => {
                w.write_event(ev.borrow())?;
                w.write_event(Event::Empty(calc()))?;
                done = true;
            }
            Event::Empty(ref e) if !done && e.local_name().as_ref() == b"definedNames" => {
                w.write_event(ev.borrow())?;
                w.write_event(Event::Empty(calc()))?;
                done = true;
            }
            Event::Start(ref e) | Event::Empty(ref e)
                if !done
                    && matches!(
                        e.local_name().as_ref(),
                        b"oleSize" | b"customWorkbookViews" | b"pivotCaches" | b"smartTagPr"
                            | b"smartTagTypes" | b"webPublishing" | b"fileRecoveryPr"
                            | b"webPublishObjects" | b"extLst"
                    ) =>
            {
                w.write_event(Event::Empty(calc()))?;
                done = true;
                w.write_event(ev.borrow())?;
            }
            Event::End(ref e) if !done && e.local_name().as_ref() == b"workbook" => {
                w.write_event(Event::Empty(calc()))?;
                done = true;
                w.write_event(ev.borrow())?;
            }
            Event::Eof => break,
            _ => w.write_event(ev.borrow())?,
        }
        buf.clear();
    }
    Ok(w.into_inner())
}

/// Remove empty elements matching a predicate (used to drop calcChain rel/override).
fn drop_elements(xml: &[u8], local: &[u8], pred: impl Fn(&BytesStart) -> bool) -> Result<Vec<u8>> {
    let mut rd = Reader::from_reader(xml);
    rd.config_mut().trim_text(false);
    let mut w = Writer::new(Vec::new());
    let mut buf = Vec::new();
    loop {
        let ev = rd.read_event_into(&mut buf)?;
        match ev {
            Event::Empty(ref e) if e.local_name().as_ref() == local && pred(e) => {}
            Event::Eof => break,
            _ => w.write_event(ev.borrow())?,
        }
        buf.clear();
    }
    Ok(w.into_inner())
}

fn cmd_patch(input: &str, output: &str, sheet: &str, specs: &[String]) -> Result<()> {
    let mut edits: BTreeMap<u32, BTreeMap<u32, Edit>> = BTreeMap::new();
    for s in specs {
        let (r, v) = s.split_once('=').ok_or_else(|| anyhow!("bad spec {s}"))?;
        let (row, col) = parse_ref(r)?;
        let e = if let Some(f) = v.strip_prefix('=') {
            Edit::Formula(f.to_string())
        } else {
            Edit::Number(v.parse().with_context(|| format!("not a number: {v}"))?)
        };
        edits.entry(row).or_default().insert(col, e);
    }
    let t0 = std::time::Instant::now();
    let mut z = ZipArchive::new(File::open(input)?)?;
    let sp = sheet_path(&mut z, sheet)?;
    let (new_sheet, overwrote_formula) = patch_sheet(&read_entry(&mut z, &sp)?, &edits)?;
    let mut replaced: HashMap<String, Vec<u8>> = HashMap::new();
    replaced.insert(sp.clone(), new_sheet);
    let wb = read_entry(&mut z, "xl/workbook.xml")?;
    let new_wb = patch_workbook(&wb)?;
    if new_wb != wb {
        replaced.insert("xl/workbook.xml".into(), new_wb); // else: raw-copied, byte-identical
    }
    let has_chain = z.index_for_name("xl/calcChain.xml").is_some();
    let drop_chain = has_chain && overwrote_formula;
    if drop_chain {
        let rels = read_entry(&mut z, "xl/_rels/workbook.xml.rels")?;
        replaced.insert(
            "xl/_rels/workbook.xml.rels".into(),
            drop_elements(&rels, b"Relationship", |e| attr(e, b"Type").is_some_and(|t| t.ends_with("/calcChain")))?,
        );
        let ct = read_entry(&mut z, "[Content_Types].xml")?;
        replaced.insert(
            "[Content_Types].xml".into(),
            drop_elements(&ct, b"Override", |e| attr(e, b"PartName").as_deref() == Some("/xl/calcChain.xml"))?,
        );
    }

    let tmp = format!("{output}.tmp");
    let mut out = ZipWriter::new(File::create(&tmp)?);
    for i in 0..z.len() {
        let f = z.by_index_raw(i)?;
        let name = f.name().to_string();
        if drop_chain && name == "xl/calcChain.xml" {
            continue;
        }
        if let Some(data) = replaced.get(&name) {
            drop(f);
            out.start_file(name, SimpleFileOptions::default().compression_method(CompressionMethod::Deflated))?;
            out.write_all(data)?;
        } else {
            out.raw_copy_file(f)?;
        }
    }
    out.finish()?;
    std::fs::rename(&tmp, output)?; // atomic replace
    eprintln!(
        "patched {sp} ({} edits); calcChain: {}; {:?}",
        specs.len(),
        if drop_chain { "dropped" } else if has_chain { "kept" } else { "absent" },
        t0.elapsed()
    );
    Ok(())
}

fn cmd_verify(a: &str, b: &str) -> Result<()> {
    let mut za = ZipArchive::new(File::open(a)?)?;
    let mut zb = ZipArchive::new(File::open(b)?)?;
    let (mut same, mut changed) = (0, 0);
    for i in 0..za.len() {
        let (name, crc, raw) = {
            let mut f = za.by_index_raw(i)?;
            let mut v = Vec::new();
            f.read_to_end(&mut v)?;
            (f.name().to_string(), f.crc32(), v)
        };
        let status = match zb.index_for_name(&name) {
            None => "REMOVED".to_string(),
            Some(j) => {
                let mut g = zb.by_index_raw(j)?;
                let mut v = Vec::new();
                g.read_to_end(&mut v)?;
                if g.crc32() == crc && v == raw {
                    same += 1;
                    "identical".into()
                } else {
                    changed += 1;
                    format!("CHANGED crc {crc:08x} -> {:08x}", g.crc32())
                }
            }
        };
        println!("{status:<32} {name}");
    }
    for j in 0..zb.len() {
        let n = zb.by_index_raw(j)?.name().to_string();
        if za.index_for_name(&n).is_none() {
            println!("{:<32} {n}", "ADDED");
        }
    }
    println!("== {same} identical (crc + compressed bytes), {changed} changed");
    Ok(())
}

fn cmd_read(path: &str, block: usize) -> Result<()> {
    use calamine::{open_workbook_auto, Data, Reader as _};
    let mut wb = open_workbook_auto(path)?;
    let file = std::path::Path::new(path).file_name().unwrap().to_string_lossy().into_owned();
    for name in wb.sheet_names().to_vec() {
        let range = wb.worksheet_range(&name)?;
        let formulas = wb.worksheet_formula(&name).ok();
        let Some((r0, c0)) = range.start() else { continue };
        let (h, w) = range.get_size();
        let cell = |d: &Data| match d {
            Data::Empty => String::new(),
            other => other.to_string(),
        };
        let rows: Vec<Vec<String>> = range.rows().map(|r| r.iter().map(cell).collect()).collect();
        let header = &rows[0];
        let types: Vec<&str> = range
            .rows()
            .nth(1)
            .map(|r| {
                r.iter()
                    .map(|d| match d {
                        Data::Int(_) | Data::Float(_) => "num",
                        Data::String(_) => "str",
                        Data::Bool(_) => "bool",
                        Data::DateTime(_) | Data::DateTimeIso(_) => "date",
                        Data::Empty => "empty",
                        _ => "other",
                    })
                    .collect()
            })
            .unwrap_or_default();
        let nf = formulas.as_ref().map(|f| f.used_cells().filter(|(_, _, s)| !s.is_empty()).count()).unwrap_or(0);
        let a1 = |r: u32, c: u32| format!("{}{}", num_to_col(c + 1), r + 1);
        println!(
            "## {file} › {name} › summary  [{}:{}] {h}x{w}, formulas={nf}\n   header: {header:?}\n   types:  {types:?}",
            a1(r0, c0),
            a1(r0 + h as u32 - 1, c0 + w as u32 - 1)
        );
        for (bi, chunk) in rows[1..].chunks(block).enumerate() {
            let rs = r0 + 1 + (bi * block) as u32;
            let re = rs + chunk.len() as u32 - 1;
            println!("## {file} › {name} › {}:{}", a1(rs, c0), a1(re, c0 + w as u32 - 1));
            println!("   | {} |", header.join(" | "));
            for (k, r) in chunk.iter().enumerate() {
                let rr = rs + k as u32;
                let cells: Vec<String> = r
                    .iter()
                    .enumerate()
                    .map(|(ci, v)| {
                        let f = formulas
                            .as_ref()
                            .and_then(|f| f.get_value((rr, c0 + ci as u32)))
                            .filter(|s| !s.is_empty());
                        match f {
                            Some(f) => format!("{v} [={f}]"),
                            None => v.clone(),
                        }
                    })
                    .collect();
                println!("   | {} |", cells.join(" | "));
            }
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(String::as_str) {
        Some("patch") if a.len() >= 6 => cmd_patch(&a[2], &a[3], &a[4], &a[5..]),
        Some("verify") if a.len() == 4 => cmd_verify(&a[2], &a[3]),
        Some("read") if a.len() >= 3 => cmd_read(&a[2], a.get(3).map(|s| s.parse()).transpose()?.unwrap_or(20)),
        _ => {
            eprintln!("usage: patch <in> <out> <Sheet> <A1=val|A1==formula>... | verify <a> <b> | read <in> [rows]");
            std::process::exit(2)
        }
    }
}
