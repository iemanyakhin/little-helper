//! Word documents (DOCX): the body in order — headings and paragraphs numbered among
//! non-empty body paragraphs, tables row by row — each under the heading it follows.
//! Headings are recognized by style (`Heading N`, `Заголовок N`, `Title`, or an outline
//! level in the style or the paragraph). Headers, footers, footnotes and comments are not
//! read; deleted text of tracked changes and field codes are skipped.

use std::collections::HashMap;
use std::path::Path;

use quick_xml::events::Event;

use crate::ooxml::{self, attr, event_text, local};
use crate::{Block, BlockKind, Error, Locator, Result, Sink};

/// Longest section name kept in a locator.
const SECTION_CHARS: usize = 80;

pub fn read(path: &Path, sink: &mut Sink) -> Result<()> {
    let mut pkg = ooxml::open(path)?;
    let styles = match ooxml::part(&mut pkg, "word/styles.xml")? {
        Some(xml) => heading_styles(&xml),
        None => HashMap::new(),
    };
    let doc = ooxml::part(&mut pkg, "word/document.xml")?
        .ok_or_else(|| Error::Invalid("no word/document.xml: not a Word document".into()))?;
    body(&doc, &styles, sink)
}

/// Style id → heading level (0 = title).
pub(crate) fn heading_styles(xml: &str) -> HashMap<String, u8> {
    let mut out = HashMap::new();
    let mut r = quick_xml::Reader::from_str(xml);
    let mut id: Option<String> = None;
    let mut level: Option<u8> = None;
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) if local(&e) == "style" => {
                id = attr(&e, "styleId");
                level = None;
            }
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => match local(&e).as_str() {
                "name" => {
                    if let Some(n) = attr(&e, "val")
                        && level.is_none()
                    {
                        level = level_from_name(&n);
                    }
                }
                "outlineLvl" => {
                    if let Some(l) = attr(&e, "val").and_then(|v| v.parse::<u8>().ok())
                        && l < 9
                    {
                        level = Some(l + 1);
                    }
                }
                _ => {}
            },
            Ok(Event::End(e)) if e.local_name().as_ref() == "style" => {
                if let (Some(i), Some(l)) = (id.take(), level.take()) {
                    out.insert(i, l);
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}

fn level_from_name(name: &str) -> Option<u8> {
    let n = name.trim().to_lowercase();
    if n == "title" || n == "название" || n == "заголовок" {
        return Some(0);
    }
    for prefix in ["heading", "заголовок"] {
        if let Some(rest) = n.strip_prefix(prefix) {
            return rest
                .trim()
                .parse::<u8>()
                .ok()
                .filter(|l| (1..=9).contains(l));
        }
    }
    None
}

/// Paragraph or table cell being read.
#[derive(Default)]
struct Para {
    text: String,
    style: Option<String>,
    outline: Option<u8>,
}

struct Table {
    rows: Vec<Vec<String>>,
}

fn body(xml: &str, styles: &HashMap<String, u8>, sink: &mut Sink) -> Result<()> {
    let mut r = quick_xml::Reader::from_str(xml);
    let mut para: Option<Para> = None;
    let mut in_t = false;
    // tables nest; only the outermost one becomes blocks
    let mut tbl_depth = 0usize;
    let mut table: Option<Table> = None;
    let mut n_para = 0u32;
    let mut n_table = 0u32;
    let mut section: Option<String> = None;
    let mut section_no = 0u32;
    let mut events = 0u64;
    loop {
        let ev = r
            .read_event()
            .map_err(|e| Error::Invalid(format!("word/document.xml: {e}")))?;
        events += 1;
        if events.is_multiple_of(20_000) {
            sink.check_time()?;
        }
        match ev {
            Event::Start(e) => match local(&e).as_str() {
                "p" if para.is_none() => para = Some(Para::default()),
                "t" => in_t = true,
                "pStyle" => set_style(&mut para, attr(&e, "val")),
                "outlineLvl" => set_outline(&mut para, attr(&e, "val")),
                "tbl" => {
                    tbl_depth += 1;
                    if tbl_depth == 1 {
                        table = Some(Table { rows: vec![] });
                    }
                }
                "tr" if tbl_depth == 1 => {
                    if let Some(t) = table.as_mut() {
                        t.rows.push(vec![]);
                    }
                }
                "tc" if tbl_depth == 1 => {
                    if let Some(row) = table.as_mut().and_then(|t| t.rows.last_mut()) {
                        row.push(String::new());
                    }
                }
                _ => {}
            },
            Event::Empty(e) => match local(&e).as_str() {
                "tab" => push_text(&mut para, in_t, "\t", true),
                "br" | "cr" => push_text(&mut para, in_t, "\n", true),
                "pStyle" => set_style(&mut para, attr(&e, "val")),
                "outlineLvl" => set_outline(&mut para, attr(&e, "val")),
                _ => {}
            },
            Event::End(e) => match e.local_name().as_ref() {
                "t" => in_t = false,
                "p" => {
                    let Some(p) = para.take() else { continue };
                    let text = p.text.trim().to_string();
                    if text.is_empty() {
                        continue;
                    }
                    if tbl_depth > 0 {
                        if let Some(cell) = table
                            .as_mut()
                            .and_then(|t| t.rows.last_mut())
                            .and_then(|r| r.last_mut())
                        {
                            if !cell.is_empty() {
                                cell.push(' ');
                            }
                            cell.push_str(&text.replace('\n', " "));
                        }
                        continue;
                    }
                    n_para += 1;
                    let level = p
                        .outline
                        .or_else(|| p.style.as_ref().and_then(|s| styles.get(s).copied()));
                    let heading = level.is_some();
                    if heading {
                        section_no += 1;
                        section = Some(cut(&text, SECTION_CHARS));
                    }
                    let ok = sink.push(Block {
                        locator: Locator::Paragraph {
                            paragraph: n_para,
                            section: if heading { None } else { section.clone() },
                        },
                        kind: if heading {
                            BlockKind::Heading
                        } else {
                            BlockKind::Paragraph
                        },
                        text,
                        context: if heading { None } else { section.clone() },
                        unit: format!("section:{section_no}"),
                    });
                    if !ok {
                        return Ok(());
                    }
                }
                "tbl" => {
                    tbl_depth = tbl_depth.saturating_sub(1);
                    if tbl_depth == 0
                        && let Some(t) = table.take()
                    {
                        n_table += 1;
                        if !emit_table(n_table, t, &section, section_no, sink) {
                            return Ok(());
                        }
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            other => {
                if in_t && let Some(t) = event_text(other) {
                    push_text(&mut para, true, &t, false);
                }
            }
        }
    }
    Ok(())
}

fn push_text(para: &mut Option<Para>, in_t: bool, s: &str, structural: bool) {
    if let Some(p) = para.as_mut()
        && (in_t || structural)
    {
        p.text.push_str(s);
    }
}

fn set_style(para: &mut Option<Para>, v: Option<String>) {
    if let Some(p) = para.as_mut() {
        p.style = v;
    }
}

fn set_outline(para: &mut Option<Para>, v: Option<String>) {
    if let Some(p) = para.as_mut()
        && let Some(l) = v.and_then(|v| v.parse::<u8>().ok())
        && l < 9
    {
        p.outline = Some(l + 1);
    }
}

/// One block per non-empty row (`cell | cell`), the first row as context of the others.
fn emit_table(
    n: u32,
    t: Table,
    section: &Option<String>,
    section_no: u32,
    sink: &mut Sink,
) -> bool {
    let rows: Vec<String> = t
        .rows
        .iter()
        .map(|r| r.iter().map(|c| c.trim()).collect::<Vec<_>>().join(" | "))
        .collect();
    let header = rows.first().cloned();
    for (i, row) in rows.iter().enumerate() {
        if row.replace('|', "").trim().is_empty() {
            continue;
        }
        let ok = sink.push(Block {
            locator: Locator::Table {
                table: n,
                row: Some(i as u32 + 1),
                section: section.clone(),
            },
            kind: BlockKind::Table,
            text: row.clone(),
            context: if i == 0 {
                section.clone()
            } else {
                header.clone()
            },
            unit: format!("section:{section_no}"),
        });
        if !ok {
            return false;
        }
    }
    true
}

pub(crate) fn cut(s: &str, max: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= max {
        s
    } else {
        format!("{}…", s.chars().take(max).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_style_names() {
        assert_eq!(level_from_name("heading 2"), Some(2));
        assert_eq!(level_from_name("Заголовок 1"), Some(1));
        assert_eq!(level_from_name("Title"), Some(0));
        assert_eq!(level_from_name("Normal"), None);
    }
}
