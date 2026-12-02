//! An OOXML package held in memory for editing: parts are read on demand, changed parts are
//! collected, and [`Package::finish`] writes a new zip where every unchanged entry is copied
//! raw (same compressed bytes, CRC and order) and changed entries are recompressed.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;

use crate::{Error, MAX_PART_BYTES, Result};

pub struct Package {
    zip: zip::ZipArchive<Cursor<Vec<u8>>>,
    changed: BTreeMap<String, String>,
    removed: BTreeSet<String>,
}

impl Package {
    pub fn new(bytes: Vec<u8>) -> Result<Package> {
        let zip = zip::ZipArchive::new(Cursor::new(bytes))
            .map_err(|e| Error::Invalid(format!("not an OOXML package: {e}")))?;
        Ok(Package {
            zip,
            changed: BTreeMap::new(),
            removed: BTreeSet::new(),
        })
    }

    /// The current text of a part (a changed one if it was set), `None` when missing.
    pub fn part(&mut self, name: &str) -> Result<Option<String>> {
        if self.removed.contains(name) {
            return Ok(None);
        }
        if let Some(s) = self.changed.get(name) {
            return Ok(Some(s.clone()));
        }
        let f = match self.zip.by_name(name) {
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

    pub fn require(&mut self, name: &str) -> Result<String> {
        self.part(name)?
            .ok_or_else(|| Error::Invalid(format!("the package has no {name}")))
    }

    pub fn names(&self) -> Vec<String> {
        self.zip
            .file_names()
            .filter_map(|n| n.ok().map(|n| n.into_owned()))
            .filter(|n| !self.removed.contains(n))
            .collect()
    }

    /// Replace a part's text; unchanged text is not recorded (the entry stays a raw copy).
    pub fn set(&mut self, name: &str, xml: String) -> Result<()> {
        let original = self.original(name)?;
        if original.as_deref() == Some(xml.as_str()) {
            self.changed.remove(name);
        } else {
            self.changed.insert(name.to_string(), xml);
        }
        Ok(())
    }

    pub fn remove(&mut self, name: &str) {
        self.changed.remove(name);
        self.removed.insert(name.to_string());
    }

    fn original(&mut self, name: &str) -> Result<Option<String>> {
        let saved = self.changed.remove(name);
        let removed = self.removed.remove(name);
        let r = self.part(name);
        if let Some(s) = saved {
            self.changed.insert(name.to_string(), s);
        }
        if removed {
            self.removed.insert(name.to_string());
        }
        r
    }

    /// Names of changed and removed parts, sorted.
    pub fn touched(&self) -> Vec<String> {
        let mut v: Vec<String> = self.changed.keys().cloned().collect();
        v.extend(self.removed.iter().map(|r| format!("-{r}")));
        v.sort();
        v
    }

    /// Every changed part must be well-formed XML.
    pub fn check_xml(&self) -> Result<()> {
        for (name, xml) in &self.changed {
            let mut r = quick_xml::Reader::from_str(xml);
            r.config_mut().check_end_names = true;
            loop {
                match r.read_event() {
                    Ok(quick_xml::events::Event::Eof) => break,
                    Ok(_) => {}
                    Err(e) => {
                        return Err(Error::Invalid(format!(
                            "edited {name} is not well-formed: {e}"
                        )));
                    }
                }
            }
        }
        Ok(())
    }

    /// The new package bytes.
    pub fn finish(mut self) -> Result<Vec<u8>> {
        let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let opts =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let zerr = |e: zip::result::ZipError| Error::Invalid(format!("writing the package: {e}"));
        for i in 0..self.zip.len() {
            let name = {
                let f = self.zip.by_index_raw(i).map_err(zerr)?;
                f.name().map_err(zerr)?.into_owned()
            };
            if self.removed.contains(&name) {
                continue;
            }
            if let Some(xml) = self.changed.get(&name) {
                out.start_file(name.as_str(), opts).map_err(zerr)?;
                out.write_all(xml.as_bytes())
                    .map_err(|e| Error::Invalid(format!("writing {name}: {e}")))?;
            } else {
                let f = self.zip.by_index_raw(i).map_err(zerr)?;
                out.raw_copy_file(f).map_err(zerr)?;
            }
        }
        Ok(out.finish().map_err(zerr)?.into_inner())
    }
}

/// Escape text for XML character data and attribute values.
pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c => o.push(c),
        }
    }
    o
}

/// Apply byte-range replacements (sorted by start, non-overlapping) to `s`.
pub fn splice(s: &str, mut edits: Vec<(usize, usize, String)>) -> Result<String> {
    edits.sort_by_key(|e| (e.0, e.1));
    let mut out = String::with_capacity(s.len() + 256);
    let mut at = 0usize;
    for (start, end, text) in edits {
        if start < at || end < start || end > s.len() {
            return Err(Error::Invalid("overlapping edits in one part".into()));
        }
        out.push_str(&s[at..start]);
        out.push_str(&text);
        at = end;
    }
    out.push_str(&s[at..]);
    Ok(out)
}
