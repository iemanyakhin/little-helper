//! Small helpers on raw XML text: attributes of a start tag, element prefixes, text.

use quick_xml::events::Event;

use crate::{Error, Result};

/// Value of attribute `name` (full name, e.g. `r` or `xml:space`) in a raw start tag.
pub fn get_attr(tag: &str, name: &str) -> Option<String> {
    let (_, start, end) = attr_value_range(tag, name)?;
    let raw = &tag[start..end];
    Some(
        quick_xml::escape::unescape(raw)
            .map(|c| c.into_owned())
            .unwrap_or_else(|_| raw.to_string()),
    )
}

/// Byte range of the value of attribute `name` inside a raw start tag.
/// (start of the attribute name, value start, value end).
fn attr_value_range(tag: &str, name: &str) -> Option<(usize, usize, usize)> {
    let b = tag.as_bytes();
    // skip the element name
    let mut i = 1;
    while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' && b[i] != b'/' {
        i += 1;
    }
    loop {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() || b[i] == b'>' || b[i] == b'/' {
            return None;
        }
        let ns = i;
        while i < b.len() && b[i] != b'=' && !b[i].is_ascii_whitespace() {
            i += 1;
        }
        let key = &tag[ns..i];
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'=') {
            i += 1;
        }
        let q = *b.get(i)?;
        if q != b'"' && q != b'\'' {
            return None;
        }
        let vs = i + 1;
        let ve = vs + tag[vs..].find(q as char)?;
        if key == name {
            return Some((ns, vs, ve));
        }
        i = ve + 1;
    }
}

/// The start tag with attribute `name` set to `value` (added before the end when missing).
pub fn set_attr(tag: &str, name: &str, value: &str) -> String {
    let v = super::package::esc(value);
    match attr_value_range(tag, name) {
        Some((_, s, e)) => format!("{}{v}{}", &tag[..s], &tag[e..]),
        None => {
            let cut = if tag.ends_with("/>") {
                tag.len() - 2
            } else {
                tag.len() - 1
            };
            format!("{} {name}=\"{v}\"{}", tag[..cut].trim_end(), &tag[cut..])
        }
    }
}

/// `x:` for `<x:row ...>`, empty for `<row ...>`.
pub fn prefix_of(tag: &str) -> String {
    let name: String = tag
        .trim_start_matches('<')
        .chars()
        .take_while(|c| !c.is_whitespace() && *c != '>' && *c != '/')
        .collect();
    match name.split_once(':') {
        Some((p, _)) => format!("{p}:"),
        None => String::new(),
    }
}

/// Unescape character data.
pub fn unescape(raw: &str) -> String {
    quick_xml::escape::unescape(raw)
        .map(|c| c.into_owned())
        .unwrap_or_else(|_| raw.to_string())
}

/// Every element: (local name, start tag range, end range of the whole element), in document
/// order. Self-closing elements end where their tag ends.
#[derive(Debug, Clone)]
pub struct Elem {
    pub local: String,
    pub start: usize,
    /// End of the start tag.
    pub tag_end: usize,
    /// End of the whole element (after its end tag).
    pub end: usize,
    pub depth: usize,
    pub empty: bool,
}

pub fn elements(xml: &str, part: &str) -> Result<Vec<Elem>> {
    let mut r = quick_xml::Reader::from_str(xml);
    // fragments (the tail of a worksheet) may close elements they did not open
    r.config_mut().check_end_names = false;
    r.config_mut().allow_unmatched_ends = true;
    let mut out: Vec<Elem> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    loop {
        let before = r.buffer_position() as usize;
        let ev = r
            .read_event()
            .map_err(|e| Error::Invalid(format!("{part}: {e}")))?;
        let after = r.buffer_position() as usize;
        match ev {
            Event::Start(e) => {
                open.push(out.len());
                out.push(Elem {
                    local: e.local_name().as_ref().to_string(),
                    start: before,
                    tag_end: after,
                    end: after,
                    depth: open.len() - 1,
                    empty: false,
                });
            }
            Event::Empty(e) => out.push(Elem {
                local: e.local_name().as_ref().to_string(),
                start: before,
                tag_end: after,
                end: after,
                depth: open.len(),
                empty: true,
            }),
            Event::End(_) => {
                if let Some(i) = open.pop() {
                    out[i].end = after;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out)
}

/// Text content of an element (`<t>…</t>` → unescaped inner text), `""` when self-closing.
pub fn inner(xml: &str, e: &Elem) -> String {
    if e.empty {
        return String::new();
    }
    let body = &xml[e.tag_end..e.end];
    let close = body.rfind("</").unwrap_or(body.len());
    let raw = &body[..close];
    if let Some(c) = raw
        .strip_prefix("<![CDATA[")
        .and_then(|s| s.strip_suffix("]]>"))
    {
        return c.to_string();
    }
    unescape(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attributes() {
        let t = r#"<c r="B3" s="4" t="s">"#;
        assert_eq!(get_attr(t, "s").as_deref(), Some("4"));
        assert_eq!(get_attr(t, "x"), None);
        assert_eq!(set_attr(t, "r", "B5"), r#"<c r="B5" s="4" t="s">"#);
        assert_eq!(set_attr("<c/>", "r", "A1"), r#"<c r="A1"/>"#);
        assert_eq!(prefix_of("<x:row r=\"1\">"), "x:");
        assert_eq!(prefix_of("<row>"), "");
    }
}
