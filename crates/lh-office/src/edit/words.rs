//! Text inside WordprocessingML and DrawingML parts: paragraphs (`w:p`, `a:p`) made of runs
//! (`w:r`, `a:r`) whose text nodes (`w:t`, `a:t`) are edited in place, so every run keeps its
//! formatting. A match that spans runs is written into the run where it starts and removed
//! from the following ones (the replacement takes the first run's formatting).

use super::package::esc;
use super::xml::{Elem, get_attr, inner, prefix_of, set_attr};
use crate::{Error, Result};

/// A paragraph: its element index and the indexes of its text nodes.
#[derive(Debug, Clone)]
pub struct Para {
    pub elem: usize,
    pub nodes: Vec<usize>,
    /// Indexes of enclosing elements, outermost first.
    pub ancestors: Vec<usize>,
}

/// Paragraphs in document order (innermost paragraph owns a text node). `ancestors` of each
/// paragraph are recorded so callers can tell body, table and shape paragraphs apart.
pub fn paragraphs(els: &[Elem]) -> Vec<Para> {
    let mut out: Vec<Para> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut open_p: Vec<usize> = Vec::new(); // indexes into `out`
    for (i, e) in els.iter().enumerate() {
        while let Some(&top) = stack.last() {
            if els[top].end <= e.start {
                stack.pop();
                if els[top].local == "p" {
                    open_p.pop();
                }
            } else {
                break;
            }
        }
        if e.local == "p" {
            out.push(Para {
                elem: i,
                nodes: vec![],
                ancestors: stack.clone(),
            });
            if !e.empty {
                open_p.push(out.len() - 1);
            }
        } else if e.local == "t"
            && stack.last().is_some_and(|&p| els[p].local == "r")
            && let Some(&p) = open_p.last()
        {
            out[p].nodes.push(i);
        }
        if !e.empty {
            stack.push(i);
        }
    }
    out
}

/// Text of a paragraph (text nodes only).
pub fn text(xml: &str, els: &[Elem], p: &Para) -> String {
    p.nodes.iter().map(|&n| inner(xml, &els[n])).collect()
}

/// Whether element `a` contains element `b`.
pub fn contains(els: &[Elem], a: usize, b: usize) -> bool {
    els[a].start <= els[b].start && els[b].end <= els[a].end && a != b
}

/// A text node rewritten: `(start, end, new xml)`.
pub fn node_edit(xml: &str, e: &Elem, new: &str, space_attr: bool) -> (usize, usize, String) {
    let tag = &xml[e.start..e.tag_end];
    let p = prefix_of(tag);
    let mut open = if e.empty {
        format!("{}>", tag[..tag.len() - 2].trim_end())
    } else {
        tag.to_string()
    };
    if space_attr
        && (new.starts_with(char::is_whitespace) || new.ends_with(char::is_whitespace))
        && get_attr(&open, "xml:space").is_none()
    {
        open = set_attr(&open, "xml:space", "preserve");
    }
    (e.start, e.end, format!("{open}{}</{p}t>", esc(new)))
}

/// Replace every occurrence of `find` in the paragraph; returns the edits and the count.
pub fn replace_in(
    xml: &str,
    els: &[Elem],
    p: &Para,
    find: &str,
    replace: &str,
    space_attr: bool,
) -> (Vec<(usize, usize, String)>, usize) {
    let texts: Vec<String> = p.nodes.iter().map(|&n| inner(xml, &els[n])).collect();
    let full: String = texts.concat();
    let matches: Vec<(usize, usize)> = full
        .match_indices(find)
        .map(|(s, m)| (s, s + m.len()))
        .collect();
    if matches.is_empty() {
        return (vec![], 0);
    }
    let mut edits = Vec::new();
    let mut offset = 0usize;
    for (k, t) in texts.iter().enumerate() {
        let (ns, ne) = (offset, offset + t.len());
        offset = ne;
        let mut new = String::new();
        for (ci, ch) in t.char_indices() {
            let pos = ns + ci;
            if matches.iter().any(|m| m.0 == pos) {
                new.push_str(replace);
            }
            if matches.iter().any(|m| m.0 <= pos && pos < m.1) {
                continue;
            }
            new.push(ch);
        }
        if new != *t {
            edits.push(node_edit(xml, &els[p.nodes[k]], &new, space_attr));
        }
    }
    (edits, matches.len())
}

/// Put `text` into the first text node of the paragraphs and empty the others; when there is
/// no text node, a run is added to the first paragraph.
pub fn set_text(
    xml: &str,
    els: &[Elem],
    paras: &[&Para],
    text: &str,
    space_attr: bool,
    drawing: bool,
) -> Result<Vec<(usize, usize, String)>> {
    let mut edits = Vec::new();
    let mut placed = false;
    for p in paras {
        for &n in &p.nodes {
            let new = if placed { "" } else { text };
            placed = true;
            if inner(xml, &els[n]) != new {
                edits.push(node_edit(xml, &els[n], new, space_attr));
            }
        }
    }
    if placed {
        return Ok(edits);
    }
    let Some(p) = paras.first() else {
        return Err(Error::Invalid("the cell has no paragraph".into()));
    };
    let e = &els[p.elem];
    let tag = &xml[e.start..e.tag_end];
    let pre = prefix_of(tag);
    let t_open = if space_attr {
        format!("<{pre}t xml:space=\"preserve\">")
    } else {
        format!("<{pre}t>")
    };
    let run = format!("<{pre}r>{t_open}{}</{pre}t></{pre}r>", esc(text));
    if e.empty {
        let open = format!("{}>", tag[..tag.len() - 2].trim_end());
        edits.push((e.start, e.end, format!("{open}{run}</{pre}p>")));
        return Ok(edits);
    }
    // before a:endParaRPr (DrawingML: it must stay last), else before </p>
    let mut at = xml[e.tag_end..e.end]
        .rfind("</")
        .map(|i| i + e.tag_end)
        .unwrap_or(e.end);
    if drawing
        && let Some(end_rpr) = els
            .iter()
            .find(|x| x.local == "endParaRPr" && x.start >= e.tag_end && x.end <= e.end)
    {
        at = end_rpr.start;
    }
    edits.push((at, at, run));
    Ok(edits)
}
