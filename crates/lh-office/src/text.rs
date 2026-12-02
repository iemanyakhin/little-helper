//! CSV/TSV (rows with A1 addresses, like a sheet without a name), Markdown (sections by `#`
//! headings) and plain text (paragraphs by blank lines), all with line or cell locators.
//! Bytes that are not UTF-8 are decoded as Windows-1251 (common for Russian CSV exports).

use std::path::Path;

use crate::docx::cut;
use crate::sheet::row_text;
use crate::{Block, BlockKind, Locator, Result, Sink, cell_name, read_err};

/// Largest paragraph block of a text file.
const PARA_CHARS: usize = 1500;

/// UTF-8 (BOM stripped), else Windows-1251.
pub fn decode(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::WINDOWS_1251.decode(bytes).0.into_owned(),
    }
}

fn delimiter(path: &Path, first_line: &str) -> char {
    if path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("tsv"))
    {
        return '\t';
    }
    let count = |d: char| first_line.matches(d).count();
    [',', ';', '\t']
        .into_iter()
        .max_by_key(|d| (count(*d), *d == ','))
        .unwrap_or(',')
}

/// RFC 4180 records (quoted fields with `""` escapes and newlines).
pub fn parse_csv(text: &str, delim: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' && field.is_empty() {
            quoted = true;
        } else if c == delim {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            rows.push(std::mem::take(&mut row));
        } else {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

pub fn read_csv(path: &Path, sink: &mut Sink) -> Result<()> {
    let bytes = std::fs::read(path).map_err(|e| read_err(path, e))?;
    let text = decode(&bytes);
    let delim = delimiter(path, text.lines().next().unwrap_or(""));
    let rows = parse_csv(&text, delim);
    let cells: Vec<(u32, Vec<(u32, String)>)> = rows
        .iter()
        .enumerate()
        .map(|(r, row)| {
            (
                r as u32,
                row.iter()
                    .enumerate()
                    .filter(|(_, v)| !v.trim().is_empty())
                    .map(|(c, v)| (c as u32, v.trim().to_string()))
                    .collect::<Vec<_>>(),
            )
        })
        .filter(|(_, r)| !r.is_empty())
        .collect();
    let Some((first_row, header_cells)) = cells.first() else {
        return Ok(());
    };
    let last_row = cells.last().map(|(r, _)| *r).unwrap_or(0);
    let max_col = cells
        .iter()
        .flat_map(|(_, r)| r.iter().map(|(c, _)| *c))
        .max()
        .unwrap_or(0);
    let header_line = row_text(*first_row, header_cells);
    let header = header_cells
        .iter()
        .map(|(_, v)| v.as_str())
        .collect::<Vec<_>>()
        .join(" | ");
    let range = format!(
        "{}:{}",
        cell_name(*first_row, 0),
        cell_name(last_row, max_col)
    );
    let summary = format!(
        "Table: {range}, {} rows × {} columns; header: {header}",
        cells.len(),
        max_col + 1
    );
    if !sink.push(Block {
        locator: Locator::Cells { sheet: None, range },
        kind: BlockKind::SheetSummary,
        text: summary,
        context: None,
        unit: "table".into(),
    }) {
        return Ok(());
    }
    for (r, row) in &cells {
        let (Some(a), Some(b)) = (row.first(), row.last()) else {
            continue;
        };
        let range = if a.0 == b.0 {
            cell_name(*r, a.0)
        } else {
            format!("{}:{}", cell_name(*r, a.0), cell_name(*r, b.0))
        };
        let ok = sink.push(Block {
            locator: Locator::Cells { sheet: None, range },
            kind: BlockKind::Row,
            text: row_text(*r, row),
            context: (r != first_row).then(|| header_line.clone()),
            unit: "table".into(),
        });
        if !ok {
            break;
        }
    }
    Ok(())
}

pub fn read_text(path: &Path, markdown: bool, sink: &mut Sink) -> Result<()> {
    let bytes = std::fs::read(path).map_err(|e| read_err(path, e))?;
    if bytes.iter().take(8192).any(|b| *b == 0) {
        return Err(crate::Error::Invalid("binary data in a text file".into()));
    }
    let text = decode(&bytes);
    let mut section: Option<String> = None;
    let mut section_no = 0u32;
    let mut cur: Vec<&str> = Vec::new();
    let mut start = 0u32;
    let mut chars = 0usize;
    let mut in_fence = false;
    let flush = |cur: &mut Vec<&str>,
                 start: u32,
                 chars: &mut usize,
                 section: &Option<String>,
                 section_no: u32,
                 sink: &mut Sink|
     -> bool {
        if cur.is_empty() {
            return true;
        }
        let end = start + cur.len() as u32 - 1;
        let text = cur.join("\n");
        cur.clear();
        *chars = 0;
        sink.push(Block {
            locator: Locator::Lines { start, end },
            kind: BlockKind::Paragraph,
            text,
            context: section.clone(),
            unit: format!("section:{section_no}"),
        })
    };
    for (i, line) in text.lines().enumerate() {
        let n = i as u32 + 1;
        if markdown && line.trim_start().starts_with("```") {
            in_fence = !in_fence;
        }
        let heading = markdown
            && !in_fence
            && line.starts_with('#')
            && line.trim_start_matches('#').starts_with(' ');
        if heading {
            if !flush(&mut cur, start, &mut chars, &section, section_no, sink) {
                return Ok(());
            }
            let title = line.trim_start_matches('#').trim().to_string();
            section_no += 1;
            section = Some(cut(&title, 80));
            if !sink.push(Block {
                locator: Locator::Lines { start: n, end: n },
                kind: BlockKind::Heading,
                text: title,
                context: None,
                unit: format!("section:{section_no}"),
            }) {
                return Ok(());
            }
            continue;
        }
        if line.trim().is_empty() && !in_fence {
            if !flush(&mut cur, start, &mut chars, &section, section_no, sink) {
                return Ok(());
            }
            continue;
        }
        if chars + line.len() > PARA_CHARS
            && !flush(&mut cur, start, &mut chars, &section, section_no, sink)
        {
            return Ok(());
        }
        if cur.is_empty() {
            start = n;
        }
        chars += line.len();
        cur.push(line);
        if n.is_multiple_of(5000) {
            sink.check_time()?;
        }
    }
    flush(&mut cur, start, &mut chars, &section, section_no, sink);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_quotes_and_delimiters() {
        let rows = parse_csv("a;\"b;c\";\"say \"\"hi\"\"\"\n1;2;3\n", ';');
        assert_eq!(
            rows,
            vec![vec!["a", "b;c", "say \"hi\""], vec!["1", "2", "3"]]
        );
        assert_eq!(delimiter(Path::new("x.csv"), "a;b;c"), ';');
        assert_eq!(delimiter(Path::new("x.csv"), "a,b"), ',');
    }

    #[test]
    fn cp1251_fallback() {
        let (bytes, _, _) = encoding_rs::WINDOWS_1251.encode("Итого;100");
        assert_eq!(decode(&bytes), "Итого;100");
        assert_eq!(decode("\u{feff}abc".as_bytes()), "abc");
    }
}
