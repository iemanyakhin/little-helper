//! OOXML package helpers: parts of a zip with a size guard, relationships, element names.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use quick_xml::events::{BytesStart, Event};

use crate::{Error, MAX_PART_BYTES, Result, read_err};

pub type Package = zip::ZipArchive<BufReader<File>>;

pub fn open(path: &Path) -> Result<Package> {
    let f = File::open(path).map_err(|e| read_err(path, e))?;
    zip::ZipArchive::new(BufReader::new(f))
        .map_err(|e| Error::Invalid(format!("not an OOXML package: {e}")))
}

/// A part's text, or `None` when the package has no such part.
pub fn part(pkg: &mut Package, name: &str) -> Result<Option<String>> {
    let f = match pkg.by_name(name) {
        Ok(f) => f,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(e) => return Err(Error::Invalid(format!("{name}: {e}"))),
    };
    let mut s = String::new();
    f.take(MAX_PART_BYTES + 1)
        .read_to_string(&mut s)
        .map_err(|e| Error::Invalid(format!("{name}: {e}")))?;
    if s.len() as u64 > MAX_PART_BYTES {
        return Err(Error::Invalid(format!(
            "{name} is larger than {MAX_PART_BYTES} bytes uncompressed"
        )));
    }
    Ok(Some(s))
}

/// Local name of an element (`w:p` → `p`).
pub fn local(e: &BytesStart) -> String {
    e.local_name().as_ref().to_string()
}

/// Value of an attribute by local name (`w:val`, `r:id` → `val`, `id`).
pub fn attr(e: &BytesStart, name: &str) -> Option<String> {
    e.attributes().flatten().find_map(|a| {
        (a.key.local_name().as_ref() == name).then(|| {
            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map(|v| v.into_owned())
                .unwrap_or_else(|_| a.value.to_string())
        })
    })
}

/// Value of an attribute by its full name (`r:id`).
pub fn attr_full(e: &BytesStart, name: &str) -> Option<String> {
    e.attributes().flatten().find_map(|a| {
        (a.key.as_ref() == name).then(|| {
            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map(|v| v.into_owned())
                .unwrap_or_else(|_| a.value.to_string())
        })
    })
}

/// Text carried by a text-like event (character data, an entity or character reference,
/// CDATA); `None` for other events.
pub fn event_text(ev: Event<'_>) -> Option<String> {
    match ev {
        Event::Text(t) => {
            let raw = t.into_inner();
            let raw = raw.to_string();
            Some(
                quick_xml::escape::unescape(&raw)
                    .map(|c| c.into_owned())
                    .unwrap_or(raw),
            )
        }
        Event::GeneralRef(g) => {
            let raw = g.into_inner();
            let name = raw.to_string();
            let s = format!("&{name};");
            Some(
                quick_xml::escape::unescape(&s)
                    .map(|c| c.into_owned())
                    .unwrap_or(s),
            )
        }
        Event::CData(c) => Some(c.into_inner().to_string()),
        _ => None,
    }
}

/// Relationships of a part: id → (type suffix after the last `/`, resolved target path).
pub fn rels(pkg: &mut Package, part_name: &str) -> Result<HashMap<String, (String, String)>> {
    let (dir, file) = match part_name.rsplit_once('/') {
        Some((d, f)) => (d.to_string(), f.to_string()),
        None => (String::new(), part_name.to_string()),
    };
    let rels_name = if dir.is_empty() {
        format!("_rels/{file}.rels")
    } else {
        format!("{dir}/_rels/{file}.rels")
    };
    let mut out = HashMap::new();
    let Some(xml) = part(pkg, &rels_name)? else {
        return Ok(out);
    };
    let mut r = quick_xml::Reader::from_str(&xml);
    loop {
        match r.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) if local(&e) == "Relationship" => {
                let (Some(id), Some(ty), Some(target)) =
                    (attr(&e, "Id"), attr(&e, "Type"), attr(&e, "Target"))
                else {
                    continue;
                };
                let ty = ty.rsplit('/').next().unwrap_or("").to_string();
                out.insert(id, (ty, resolve(&dir, &target)));
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(Error::Invalid(format!("{rels_name}: {e}"))),
            _ => {}
        }
    }
    Ok(out)
}

/// `ppt/slides` + `../notesSlides/notesSlide1.xml` → `ppt/notesSlides/notesSlide1.xml`.
pub fn resolve(dir: &str, target: &str) -> String {
    if let Some(abs) = target.strip_prefix('/') {
        return abs.to_string();
    }
    let mut parts: Vec<&str> = if dir.is_empty() {
        vec![]
    } else {
        dir.split('/').collect()
    };
    for seg in target.split('/') {
        match seg {
            ".." => {
                parts.pop();
            }
            "." | "" => {}
            s => parts.push(s),
        }
    }
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_relative_targets() {
        assert_eq!(
            resolve("ppt/slides", "../notesSlides/notesSlide1.xml"),
            "ppt/notesSlides/notesSlide1.xml"
        );
        assert_eq!(resolve("ppt", "slides/slide1.xml"), "ppt/slides/slide1.xml");
        assert_eq!(resolve("ppt", "/ppt/slides/s.xml"), "ppt/slides/s.xml");
    }
}
