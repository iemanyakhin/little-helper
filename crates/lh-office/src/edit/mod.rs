//! Editing office documents by typed operations (spec: office-edit).
//!
//! [`plan`] validates the operations, applies them to an in-memory copy and returns the new
//! bytes with a cell/paragraph diff; nothing is written. [`Versions::apply`] then keeps the
//! previous file, writes the new one atomically (temporary file, read-back check, rename) and
//! records the version; [`Versions::undo`] puts the previous file back.
//!
//! Formatting is kept by editing OOXML surgically: only the parts an operation touches are
//! rewritten, every other zip entry is copied raw (same compressed bytes and CRC), and inside
//! a rewritten part only the touched elements change.

mod docx;
pub mod formula;
mod package;
mod pptx;
mod versions;
mod words;
mod xlsx;
mod xml;

use std::path::Path;

use serde::{Deserialize, Serialize};

pub use versions::{Version, Versions};

use crate::{Error, Format, Result};

/// Operations in one edit, at most.
pub const MAX_OPS: usize = 200;
/// Rows one `insert_rows`/`delete_rows` may add or remove.
pub const MAX_ROWS: u32 = 10_000;
/// Characters of a text or a formula in one operation.
pub const MAX_TEXT: usize = 32_000;
/// Largest file edited (same as the reader).
pub const MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;

/// A cell value: a number, a boolean or text (`""` clears the cell's value).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum CellValue {
    Bool(bool),
    Number(f64),
    Text(String),
}

/// One typed edit. Cells use A1 notation with an optional sheet (`Лист1!B3`, `'Q 4'!B3`; the
/// first sheet when omitted); rows, paragraphs, tables, slides and columns are 1-based and
/// numbered as `office_read` shows them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Op {
    /// XLSX: set a cell's value (the formula, if any, is removed; the style is kept).
    SetCell { cell: String, value: CellValue },
    /// XLSX: set a cell's formula (`=SUM(B2:B7)` or without `=`); recalculated on open.
    SetFormula { cell: String, formula: String },
    /// XLSX: insert `count` empty rows before row `at`.
    InsertRows {
        #[serde(default)]
        sheet: Option<String>,
        at: u32,
        #[serde(default = "one")]
        count: u32,
    },
    /// XLSX: delete `count` rows starting at row `at`.
    DeleteRows {
        #[serde(default)]
        sheet: Option<String>,
        at: u32,
        #[serde(default = "one")]
        count: u32,
    },
    /// DOCX/PPTX: replace every occurrence of `find` (in one paragraph, slide or shape when
    /// given); runs keep their formatting.
    ReplaceText {
        find: String,
        replace: String,
        #[serde(default)]
        paragraph: Option<u32>,
        #[serde(default)]
        slide: Option<u32>,
        #[serde(default)]
        shape: Option<String>,
    },
    /// DOCX/PPTX: set the text of a table cell (PPTX needs `slide`).
    TableCell {
        #[serde(default)]
        slide: Option<u32>,
        #[serde(default = "one")]
        table: u32,
        row: u32,
        col: u32,
        text: String,
    },
    /// DOCX: add a paragraph after paragraph `after`, formatted like it (or with `style`).
    AddParagraph {
        after: u32,
        text: String,
        #[serde(default)]
        style: Option<String>,
    },
}

fn one() -> u32 {
    1
}

impl Op {
    pub fn name(&self) -> &'static str {
        match self {
            Op::SetCell { .. } => "set_cell",
            Op::SetFormula { .. } => "set_formula",
            Op::InsertRows { .. } => "insert_rows",
            Op::DeleteRows { .. } => "delete_rows",
            Op::ReplaceText { .. } => "replace_text",
            Op::TableCell { .. } => "table_cell",
            Op::AddParagraph { .. } => "add_paragraph",
        }
    }

    fn formats(&self) -> &'static [Format] {
        match self {
            Op::SetCell { .. }
            | Op::SetFormula { .. }
            | Op::InsertRows { .. }
            | Op::DeleteRows { .. } => &[Format::Xlsx],
            Op::ReplaceText { .. } | Op::TableCell { .. } => &[Format::Docx, Format::Pptx],
            Op::AddParagraph { .. } => &[Format::Docx],
        }
    }

    fn texts(&self) -> Vec<&str> {
        match self {
            Op::SetCell {
                cell,
                value: CellValue::Text(t),
            } => vec![cell, t],
            Op::SetCell { cell, .. } => vec![cell],
            Op::SetFormula { cell, formula } => vec![cell, formula],
            Op::InsertRows { sheet, .. } | Op::DeleteRows { sheet, .. } => {
                sheet.iter().map(String::as_str).collect()
            }
            Op::ReplaceText {
                find,
                replace,
                shape,
                ..
            } => {
                let mut v = vec![find.as_str(), replace.as_str()];
                v.extend(shape.as_deref());
                v
            }
            Op::TableCell { text, .. } => vec![text],
            Op::AddParagraph { text, style, .. } => {
                let mut v = vec![text.as_str()];
                v.extend(style.as_deref());
                v
            }
        }
    }
}

/// One line of the diff shown before an edit is approved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// `Лист1!B3`, `Лист1!5:6` (rows), `paragraph 4`, `table 1 row 2 col 3`,
    /// `slide 2 › Title 1`, `after paragraph 4`.
    pub locator: String,
    pub before: String,
    pub after: String,
}

/// A validated edit applied to an in-memory copy.
#[derive(Debug, Clone)]
pub struct Plan {
    pub format: Format,
    pub changes: Vec<Change>,
    /// Package parts rewritten (`-name` for removed ones); every other part is a raw copy.
    pub parts: Vec<String>,
    /// The edited file.
    pub bytes: Vec<u8>,
}

/// Where versions are kept: `<data>/office/versions` (the `office_edit` tool and `lh office`).
pub fn versions_dir(data: &Path) -> std::path::PathBuf {
    data.join("office").join("versions")
}

/// Formats that can be edited.
pub fn editable(format: Format) -> bool {
    matches!(format, Format::Xlsx | Format::Docx | Format::Pptx)
}

/// Check operations without a file: count, sizes and that each fits the format.
pub fn validate(format: Format, ops: &[Op]) -> Result<()> {
    if !editable(format) {
        return Err(Error::Unsupported(format!(
            "{} files cannot be edited; supported: xlsx, docx, pptx",
            format.as_str()
        )));
    }
    if ops.is_empty() {
        return Err(Error::Invalid("no operations".into()));
    }
    if ops.len() > MAX_OPS {
        return Err(Error::Invalid(format!(
            "{} operations; at most {MAX_OPS} in one edit",
            ops.len()
        )));
    }
    for (i, op) in ops.iter().enumerate() {
        if !op.formats().contains(&format) {
            return Err(Error::Invalid(format!(
                "operation {} ({}) does not apply to {} files",
                i + 1,
                op.name(),
                format.as_str()
            )));
        }
        if op.texts().iter().any(|t| t.chars().count() > MAX_TEXT) {
            return Err(Error::Invalid(format!(
                "operation {} ({}): a text is longer than {MAX_TEXT} characters",
                i + 1,
                op.name()
            )));
        }
        if let Op::ReplaceText { find, .. } = op
            && find.is_empty()
        {
            return Err(Error::Invalid(format!(
                "operation {} (replace_text): `find` is empty",
                i + 1
            )));
        }
        if let Op::TableCell {
            table, row, col, ..
        } = op
            && (*table == 0 || *row == 0 || *col == 0)
        {
            return Err(Error::Invalid(format!(
                "operation {} (table_cell): table, row and col are 1-based",
                i + 1
            )));
        }
    }
    Ok(())
}

/// Read `path` and plan the edit.
pub fn plan(path: &Path, ops: &[Op]) -> Result<Plan> {
    let format =
        Format::from_path(path).ok_or_else(|| Error::Unsupported(path.display().to_string()))?;
    validate(format, ops)?;
    let bytes = read_file(path)?;
    plan_bytes(format, bytes, ops)
}

pub(crate) fn read_file(path: &Path) -> Result<Vec<u8>> {
    let meta = std::fs::metadata(path).map_err(|e| crate::read_err(path, e))?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(Error::TooLarge {
            size: meta.len(),
            limit: MAX_FILE_BYTES,
        });
    }
    std::fs::read(path).map_err(|e| crate::read_err(path, e))
}

/// Plan the edit of a file's bytes.
pub fn plan_bytes(format: Format, bytes: Vec<u8>, ops: &[Op]) -> Result<Plan> {
    validate(format, ops)?;
    let mut pkg = package::Package::new(bytes)?;
    let mut changes = Vec::new();
    match format {
        Format::Xlsx => {
            let mut book = xlsx::Book::open(&mut pkg)?;
            for op in ops {
                book.apply(&mut pkg, op, &mut changes)?;
            }
            book.finish(&mut pkg)?;
        }
        Format::Docx => docx::apply(&mut pkg, ops, &mut changes)?,
        Format::Pptx => pptx::apply(&mut pkg, ops, &mut changes)?,
        _ => unreachable!("checked by validate"),
    }
    pkg.check_xml()?;
    let parts = pkg.touched();
    if parts.is_empty() {
        return Err(Error::Invalid(
            "the operations change nothing: the document already has these values".into(),
        ));
    }
    Ok(Plan {
        format,
        changes,
        parts,
        bytes: pkg.finish()?,
    })
}

/// The diff as text for an approval request: a header line, then one tab-separated line per
/// change (`locator<TAB>before<TAB>after`, values on one line, cut to `cell_chars`), at most
/// `max_lines` changes and a line saying how many more there are.
pub fn describe(path: &Path, changes: &[Change], max_lines: usize, cell_chars: usize) -> String {
    let one = |s: &str| {
        let s = s.replace(['\t', '\n', '\r'], " ");
        if s.chars().count() > cell_chars {
            format!("{}…", s.chars().take(cell_chars).collect::<String>())
        } else {
            s
        }
    };
    let mut out = format!(
        "{DIFF_HEADER} {} · {} change(s)\n",
        path.display(),
        changes.len()
    );
    for c in changes.iter().take(max_lines) {
        out.push_str(&format!(
            "{}\t{}\t{}\n",
            one(&c.locator),
            one(&c.before),
            one(&c.after)
        ));
    }
    if changes.len() > max_lines {
        out.push_str(&format!("… {} more\n", changes.len() - max_lines));
    }
    out
}

/// First words of [`describe`]'s header: clients recognize an office diff by it.
pub const DIFF_HEADER: &str = "office diff:";

#[cfg(test)]
mod tests;
