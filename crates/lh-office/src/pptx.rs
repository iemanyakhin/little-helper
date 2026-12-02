//! Presentations (PPTX): slides in presentation order; per slide the text of each shape
//! (named by the shape, the title first as context of the others), tables row by row, and
//! the speaker notes. Slide numbers, dates and footers are skipped.

use std::path::Path;

use quick_xml::events::Event;

use crate::docx::cut;
use crate::ooxml::{self, Package, attr, attr_full, event_text, local};
use crate::{Block, BlockKind, Error, Locator, Result, Sink};

pub fn read(path: &Path, sink: &mut Sink) -> Result<()> {
    let mut pkg = ooxml::open(path)?;
    let pres = ooxml::part(&mut pkg, "ppt/presentation.xml")?
        .ok_or_else(|| Error::Invalid("no ppt/presentation.xml: not a presentation".into()))?;
    let rels = ooxml::rels(&mut pkg, "ppt/presentation.xml")?;
    let mut slides = Vec::new();
    let mut r = quick_xml::Reader::from_str(&pres);
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) if local(&e) == "sldId" => {
                if let Some(id) = attr_full(&e, "r:id").or_else(|| attr(&e, "id"))
                    && let Some((_, target)) = rels.get(&id)
                {
                    slides.push(target.clone());
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(Error::Invalid(format!("ppt/presentation.xml: {e}"))),
            _ => {}
        }
    }
    for (i, part) in slides.iter().enumerate() {
        sink.check_time()?;
        let n = i as u32 + 1;
        if !slide(&mut pkg, n, part, sink)? {
            break;
        }
    }
    Ok(())
}

#[derive(Default)]
struct Shape {
    name: Option<String>,
    ph: Option<String>,
    paras: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl Shape {
    fn is_title(&self) -> bool {
        matches!(self.ph.as_deref(), Some("title" | "ctrTitle"))
    }
}

/// Shapes of a slide or notes part, in document order.
fn shapes(xml: &str, part: &str) -> Result<Vec<Shape>> {
    let mut r = quick_xml::Reader::from_str(xml);
    let mut stack: Vec<Shape> = Vec::new();
    let mut done: Vec<Shape> = Vec::new();
    let mut para: Option<String> = None;
    let mut in_t = false;
    let mut in_cell = false;
    loop {
        let ev = r
            .read_event()
            .map_err(|e| Error::Invalid(format!("{part}: {e}")))?;
        match ev {
            Event::Start(e) => match local(&e).as_str() {
                "sp" | "graphicFrame" => stack.push(Shape::default()),
                "cNvPr" => name_top(&mut stack, attr(&e, "name")),
                "p" => para = Some(String::new()),
                "t" => in_t = true,
                "tr" => {
                    if let Some(s) = stack.last_mut() {
                        s.rows.push(vec![]);
                    }
                }
                "tc" => {
                    in_cell = true;
                    if let Some(row) = stack.last_mut().and_then(|s| s.rows.last_mut()) {
                        row.push(String::new());
                    }
                }
                _ => {}
            },
            Event::Empty(e) => match local(&e).as_str() {
                "cNvPr" => name_top(&mut stack, attr(&e, "name")),
                "ph" => {
                    if let Some(s) = stack.last_mut() {
                        s.ph = Some(attr(&e, "type").unwrap_or_else(|| "body".into()));
                    }
                }
                "br" => {
                    if let Some(p) = para.as_mut() {
                        p.push('\n');
                    }
                }
                _ => {}
            },
            Event::End(e) => match e.local_name().as_ref() {
                "t" => in_t = false,
                "p" => {
                    let Some(p) = para.take() else { continue };
                    let p = p.trim().to_string();
                    if p.is_empty() {
                        continue;
                    }
                    let Some(s) = stack.last_mut() else { continue };
                    if in_cell {
                        if let Some(cell) = s.rows.last_mut().and_then(|r| r.last_mut()) {
                            if !cell.is_empty() {
                                cell.push(' ');
                            }
                            cell.push_str(&p.replace('\n', " "));
                        }
                    } else {
                        s.paras.push(p);
                    }
                }
                "tc" => in_cell = false,
                "sp" | "graphicFrame" => {
                    if let Some(s) = stack.pop() {
                        done.push(s);
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            other => {
                if in_t
                    && let Some(t) = event_text(other)
                    && let Some(p) = para.as_mut()
                {
                    p.push_str(&t);
                }
            }
        }
    }
    Ok(done)
}

fn name_top(stack: &mut [Shape], name: Option<String>) {
    if let Some(s) = stack.last_mut()
        && s.name.is_none()
    {
        s.name = name;
    }
}

/// Placeholders that carry no content of their own.
fn noise(ph: Option<&str>) -> bool {
    matches!(ph, Some("sldNum" | "dt" | "ftr" | "hdr" | "sldImg"))
}

/// Read one slide and its notes; `false` once the sink is full.
fn slide(pkg: &mut Package, n: u32, part: &str, sink: &mut Sink) -> Result<bool> {
    let Some(xml) = ooxml::part(pkg, part)? else {
        sink.warnings
            .push(format!("slide {n}: part {part} is missing"));
        return Ok(true);
    };
    let shapes = shapes(&xml, part)?;
    let title = shapes
        .iter()
        .find(|s| s.is_title())
        .map(|s| cut(&s.paras.join(" "), 120));
    let unit = format!("slide:{n}");
    // title first, then the other shapes in document order
    let mut ordered: Vec<&Shape> = shapes.iter().filter(|s| s.is_title()).collect();
    ordered.extend(shapes.iter().filter(|s| !s.is_title()));
    for s in ordered {
        if noise(s.ph.as_deref()) {
            continue;
        }
        let (text, kind) = if s.rows.is_empty() {
            (s.paras.join("\n"), BlockKind::Shape)
        } else {
            (
                s.rows
                    .iter()
                    .map(|r| r.iter().map(|c| c.trim()).collect::<Vec<_>>().join(" | "))
                    .collect::<Vec<_>>()
                    .join("\n"),
                BlockKind::Table,
            )
        };
        let ok = sink.push(Block {
            locator: Locator::Slide {
                slide: n,
                shape: s.name.clone(),
            },
            kind,
            text,
            context: if s.is_title() { None } else { title.clone() },
            unit: unit.clone(),
        });
        if !ok {
            return Ok(false);
        }
    }
    let rels = ooxml::rels(pkg, part)?;
    if let Some((_, notes)) = rels.values().find(|(ty, _)| ty == "notesSlide")
        && let Some(xml) = ooxml::part(pkg, notes)?
    {
        let text = shapes_text(&xml, notes)?;
        let ok = sink.push(Block {
            locator: Locator::Notes { slide: n },
            kind: BlockKind::Notes,
            text,
            context: title.clone(),
            unit,
        });
        if !ok {
            return Ok(false);
        }
    }
    Ok(true)
}

fn shapes_text(xml: &str, part: &str) -> Result<String> {
    Ok(shapes(xml, part)?
        .into_iter()
        .filter(|s| !noise(s.ph.as_deref()))
        .flat_map(|s| s.paras)
        .collect::<Vec<_>>()
        .join("\n"))
}
