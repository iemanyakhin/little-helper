//! Office documents, read-only (spec: office-read; change add-office-read, concept §5.9.1,
//! ADR 0004).
//!
//! [`read`] turns a file into [`Block`]s, each with a [`Locator`] that says exactly where it is:
//! a cell range of a sheet (`Лист1!A12:D12`), a slide and shape, speaker notes, a PDF page, a
//! paragraph or table of a Word document, lines of a text file. Answers cite locators
//! («Бюджет.xlsx, Лист1!B12»), the file index chunks blocks, `office_search` matches inside one
//! file and refines spreadsheet rows to the cell ([`refine`]).
//!
//! Formats: XLSX/XLSM/XLS/ODS (calamine: cached values and formulas), DOCX and PPTX (zip +
//! quick-xml), PDF (pdf-extract, `pdftotext` when installed as a fallback, OCR for pages without
//! a text layer), images through OCR ([`ocr`]: Apple Vision on macOS, else Tesseract), CSV/TSV,
//! Markdown and plain text (UTF-8, or Windows-1251 when the bytes are not UTF-8).
//!
//! Limits ([`Limits`]): file size, total characters (the rest is cut with a note) and a wall
//! clock budget; a read that overruns the budget fails with [`Error::Timeout`].

mod docx;
pub mod edit;
#[cfg(feature = "fixtures")]
pub mod fixtures;
#[cfg(feature = "fixtures")]
pub mod fixtures_rich;
pub mod ocr;
mod ooxml;
mod pdf;
mod pptx;
pub mod preview;
mod sheet;
mod text;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lh_core::i18n::Lang;
use serde::{Deserialize, Serialize};

/// Supported formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Xlsx,
    Xls,
    Ods,
    Docx,
    Pptx,
    Pdf,
    Csv,
    Markdown,
    Text,
    /// A picture (PNG, JPEG, TIFF, HEIC…), read only through OCR; never indexed.
    Image,
}

impl Format {
    /// By file extension (case-insensitive); `None` for anything else.
    pub fn from_path(path: &Path) -> Option<Format> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        Some(match ext.as_str() {
            "xlsx" | "xlsm" => Format::Xlsx,
            "xls" => Format::Xls,
            "ods" => Format::Ods,
            "docx" => Format::Docx,
            "pptx" => Format::Pptx,
            "pdf" => Format::Pdf,
            "csv" | "tsv" => Format::Csv,
            "md" | "markdown" => Format::Markdown,
            "txt" | "text" => Format::Text,
            e if ocr::IMAGE_EXTENSIONS.contains(&e) => Format::Image,
            _ => return None,
        })
    }

    /// The kind shown in filters: `spreadsheet`, `document`, `presentation`, `pdf`, `text`
    /// (`image` for pictures, which the file index skips, so it is not in [`KINDS`]).
    pub fn kind(self) -> &'static str {
        match self {
            Format::Xlsx | Format::Xls | Format::Ods | Format::Csv => "spreadsheet",
            Format::Docx => "document",
            Format::Pptx => "presentation",
            Format::Pdf => "pdf",
            Format::Markdown | Format::Text => "text",
            Format::Image => "image",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Format::Xlsx => "xlsx",
            Format::Xls => "xls",
            Format::Ods => "ods",
            Format::Docx => "docx",
            Format::Pptx => "pptx",
            Format::Pdf => "pdf",
            Format::Csv => "csv",
            Format::Markdown => "md",
            Format::Text => "txt",
            Format::Image => "image",
        }
    }
}

/// Kinds accepted by filters ([`Format::kind`]).
pub const KINDS: &[&str] = &["spreadsheet", "document", "presentation", "pdf", "text"];

/// Where a block is inside its file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Locator {
    /// A whole sheet (its summary).
    Sheet { sheet: String },
    /// A cell or range in A1 notation; `sheet` is `None` for CSV.
    Cells {
        sheet: Option<String>,
        range: String,
    },
    /// A slide, optionally one shape (by its name).
    Slide { slide: u32, shape: Option<String> },
    /// Speaker notes of a slide.
    Notes { slide: u32 },
    /// A PDF page (1-based).
    Page { page: u32 },
    /// A PDF page or an image (page 1) whose text was recognized by OCR: «стр. N (OCR)».
    OcrPage { page: u32 },
    /// A paragraph of a Word document (1-based among non-empty body paragraphs), with the
    /// heading it is under.
    Paragraph {
        paragraph: u32,
        section: Option<String>,
    },
    /// A table of a Word document (1-based), optionally one row.
    Table {
        table: u32,
        row: Option<u32>,
        section: Option<String>,
    },
    /// Lines of a text file (1-based, inclusive).
    Lines { start: u32, end: u32 },
}

impl Locator {
    /// Machine form, stable and parseable by [`Selector::parse`]: `Лист1!B12`, `Лист1`,
    /// `slide 3`, `notes 3`, `page 2`, `paragraph 4`, `table 1 row 2`, `lines 3-5`.
    pub fn key(&self) -> String {
        match self {
            Locator::Sheet { sheet } => sheet.clone(),
            Locator::Cells {
                sheet: Some(s),
                range,
            } => format!("{s}!{range}"),
            Locator::Cells { sheet: None, range } => range.clone(),
            Locator::Slide { slide, .. } => format!("slide {slide}"),
            Locator::Notes { slide } => format!("notes {slide}"),
            Locator::Page { page } | Locator::OcrPage { page } => format!("page {page}"),
            Locator::Paragraph { paragraph, .. } => format!("paragraph {paragraph}"),
            Locator::Table {
                table,
                row: Some(r),
                ..
            } => format!("table {table} row {r}"),
            Locator::Table { table, .. } => format!("table {table}"),
            Locator::Lines { start, end } if start == end => format!("line {start}"),
            Locator::Lines { start, end } => format!("lines {start}-{end}"),
        }
    }

    /// Human form for citations: `Лист1!B12`, `слайд 3 › «Итоги»`, `стр. 2`,
    /// `§ 2. Данные › абзац 4`.
    pub fn label(&self, lang: Lang) -> String {
        let ru = lang == Lang::Ru;
        let sec = |s: &Option<String>, rest: String| match s {
            Some(s) => format!("§ {s} › {rest}"),
            None => rest,
        };
        match self {
            Locator::Sheet { sheet } => {
                if ru {
                    format!("лист «{sheet}»")
                } else {
                    format!("sheet “{sheet}”")
                }
            }
            Locator::Cells { .. } => self.key(),
            Locator::Slide { slide, shape } => {
                let base = if ru {
                    format!("слайд {slide}")
                } else {
                    format!("slide {slide}")
                };
                match shape {
                    Some(s) if ru => format!("{base} › «{s}»"),
                    Some(s) => format!("{base} › “{s}”"),
                    None => base,
                }
            }
            Locator::Notes { slide } => {
                if ru {
                    format!("слайд {slide} › заметки")
                } else {
                    format!("slide {slide} › notes")
                }
            }
            Locator::Page { page } => {
                if ru {
                    format!("стр. {page}")
                } else {
                    format!("p. {page}")
                }
            }
            Locator::OcrPage { page } => {
                if ru {
                    format!("стр. {page} (OCR)")
                } else {
                    format!("p. {page} (OCR)")
                }
            }
            Locator::Paragraph { paragraph, section } => sec(
                section,
                if ru {
                    format!("абзац {paragraph}")
                } else {
                    format!("paragraph {paragraph}")
                },
            ),
            Locator::Table {
                table,
                row,
                section,
            } => {
                let t = match (ru, row) {
                    (true, Some(r)) => format!("таблица {table}, строка {r}"),
                    (true, None) => format!("таблица {table}"),
                    (false, Some(r)) => format!("table {table}, row {r}"),
                    (false, None) => format!("table {table}"),
                };
                sec(section, t)
            }
            Locator::Lines { start, end } => match (ru, start == end) {
                (true, true) => format!("строка {start}"),
                (true, false) => format!("строки {start}–{end}"),
                (false, true) => format!("line {start}"),
                (false, false) => format!("lines {start}–{end}"),
            },
        }
    }

    /// A citation: `Бюджет.xlsx, Лист1!B12`.
    pub fn cite(&self, file: &Path, lang: Lang) -> String {
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| file.display().to_string());
        format!("{name}, {}", self.label(lang))
    }

    /// The page of a PDF page or OCR locator.
    pub fn page_number(&self) -> Option<u32> {
        match self {
            Locator::Page { page } | Locator::OcrPage { page } => Some(*page),
            _ => None,
        }
    }

    /// The slide, page or 1-based "unit" number used by selectors.
    fn number(&self) -> Option<u32> {
        match self {
            Locator::Slide { slide, .. } | Locator::Notes { slide } => Some(*slide),
            Locator::Page { page } | Locator::OcrPage { page } => Some(*page),
            Locator::Paragraph { paragraph, .. } => Some(*paragraph),
            Locator::Table { table, .. } => Some(*table),
            Locator::Lines { start, .. } => Some(*start),
            _ => None,
        }
    }
}

/// What a block holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    /// Sheet summary: range, header, column count, formulas.
    SheetSummary,
    /// One spreadsheet row: `A12: Итого | B12: 1234500 | C12: 4500 (=SUM(C2:C11))`.
    Row,
    Heading,
    Paragraph,
    /// A table (rows on lines, cells separated by ` | `).
    Table,
    /// Text of a slide shape.
    Shape,
    Notes,
    /// Text of a PDF page (one block per paragraph).
    Page,
}

/// One unit of a document.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Block {
    pub locator: Locator,
    pub kind: BlockKind,
    pub text: String,
    /// What a reader needs next to the block when it is shown alone: the header row of a
    /// sheet, the title of a slide.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    /// Blocks with the same unit belong together (a sheet, a slide, a page, a section); the
    /// file index never puts two units into one chunk.
    pub unit: String,
}

/// A read document.
#[derive(Debug, Clone, Serialize)]
pub struct Document {
    pub path: PathBuf,
    pub format: Format,
    pub blocks: Vec<Block>,
    /// Why the document was cut short (the character limit), if it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated: Option<String>,
    /// Problems that did not stop the read (an unreadable sheet, a missing slide part).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// Read limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Largest file read (bytes).
    pub max_bytes: u64,
    /// Characters of block text kept; the rest is dropped with [`Document::truncated`].
    pub max_chars: usize,
    /// Wall-clock budget of one read.
    pub timeout: Duration,
}

impl Default for Limits {
    /// 50 MiB, 2 million characters, 30 s.
    fn default() -> Limits {
        Limits {
            max_bytes: 50 * 1024 * 1024,
            max_chars: 2_000_000,
            timeout: Duration::from_secs(30),
        }
    }
}

/// Largest decompressed XML part read from a DOCX/PPTX package (a zip bomb guard).
pub const MAX_PART_BYTES: u64 = 100 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unsupported file type: {0}")]
    Unsupported(String),
    #[error("file is too large: {size} bytes (limit {limit})")]
    TooLarge { size: u64, limit: u64 },
    #[error("reading took longer than {0:?}")]
    Timeout(Duration),
    #[error("cannot read {path}: {msg}")]
    Read { path: String, msg: String },
    #[error("invalid document: {0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Collects blocks under the limits.
pub(crate) struct Sink {
    pub blocks: Vec<Block>,
    chars: usize,
    limits: Limits,
    deadline: Instant,
    pub truncated: Option<String>,
    pub warnings: Vec<String>,
}

impl Sink {
    fn new(limits: Limits) -> Sink {
        Sink {
            blocks: Vec::new(),
            chars: 0,
            limits,
            deadline: Instant::now() + limits.timeout,
            truncated: None,
            warnings: Vec::new(),
        }
    }

    /// Add a block (empty text is skipped). `false` once the character limit is reached:
    /// readers stop then.
    pub fn push(&mut self, b: Block) -> bool {
        if self.truncated.is_some() {
            return false;
        }
        if b.text.trim().is_empty() {
            return true;
        }
        let n = b.text.chars().count();
        if self.chars + n > self.limits.max_chars {
            self.truncated = Some(format!(
                "only the first {} characters were read (limit); the rest of the file was skipped",
                self.chars
            ));
            return false;
        }
        self.chars += n;
        self.blocks.push(b);
        true
    }

    pub fn full(&self) -> bool {
        self.truncated.is_some()
    }

    /// Fail when the time budget is spent.
    pub fn check_time(&self) -> Result<()> {
        if Instant::now() > self.deadline {
            Err(Error::Timeout(self.limits.timeout))
        } else {
            Ok(())
        }
    }

    pub fn remaining(&self) -> Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }
}

pub(crate) fn read_err(path: &Path, e: impl std::fmt::Display) -> Error {
    Error::Read {
        path: path.display().to_string(),
        msg: e.to_string(),
    }
}

/// Read a document. The whole read runs on a helper thread so that a parser that does not
/// return in time (a pathological PDF) cannot hold the caller past [`Limits::timeout`].
pub fn read(path: &Path, limits: &Limits) -> Result<Document> {
    let format =
        Format::from_path(path).ok_or_else(|| Error::Unsupported(path.display().to_string()))?;
    let meta = std::fs::metadata(path).map_err(|e| read_err(path, e))?;
    if !meta.is_file() {
        return Err(read_err(path, "not a file"));
    }
    if meta.len() > limits.max_bytes {
        return Err(Error::TooLarge {
            size: meta.len(),
            limit: limits.max_bytes,
        });
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let p = path.to_path_buf();
    let l = *limits;
    std::thread::Builder::new()
        .name("lh-office-read".into())
        .spawn(move || {
            let r = std::panic::catch_unwind(|| read_now(&p, format, &l));
            let _ = tx.send(r);
        })
        .map_err(|e| read_err(path, e))?;
    match rx.recv_timeout(limits.timeout + Duration::from_secs(1)) {
        Ok(Ok(r)) => r,
        Ok(Err(_)) => Err(Error::Invalid(format!(
            "the {} parser failed on this file",
            format.as_str()
        ))),
        Err(_) => Err(Error::Timeout(limits.timeout)),
    }
}

/// [`read`] on the current thread (no hard time limit beyond the checks between units).
pub fn read_now(path: &Path, format: Format, limits: &Limits) -> Result<Document> {
    let mut sink = Sink::new(*limits);
    match format {
        Format::Xlsx | Format::Xls | Format::Ods => sheet::read(path, &mut sink)?,
        Format::Docx => docx::read(path, &mut sink)?,
        Format::Pptx => pptx::read(path, &mut sink)?,
        Format::Pdf => pdf::read(path, &mut sink)?,
        Format::Csv => text::read_csv(path, &mut sink)?,
        Format::Markdown => text::read_text(path, true, &mut sink)?,
        Format::Text => text::read_text(path, false, &mut sink)?,
        Format::Image => pdf::read_image(path, &mut sink)?,
    }
    Ok(Document {
        path: path.to_path_buf(),
        format,
        blocks: sink.blocks,
        truncated: sink.truncated,
        warnings: sink.warnings,
    })
}

/// Which blocks of a document to show (`office_read` arguments).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selector {
    /// Sheet name (exact, case-insensitive).
    pub sheet: Option<String>,
    /// A1 range on that sheet (or the CSV): rows/cells intersecting it.
    pub range: Option<String>,
    /// Slide, page, paragraph or table number range (inclusive).
    pub from: Option<u32>,
    pub to: Option<u32>,
}

impl Selector {
    /// Parse a locator key ([`Locator::key`]) into a selector: `Лист1!B2:D9`, `Лист1`,
    /// `slide 3`, `pages 2-4`, `paragraph 7`, `lines 10-20`. Unknown text selects a sheet by
    /// that name.
    pub fn parse(s: &str) -> Selector {
        let s = s.trim();
        if let Some((sheet, range)) = s.rsplit_once('!') {
            return Selector {
                sheet: Some(sheet.trim_matches('\'').to_string()),
                range: Some(range.to_string()),
                ..Default::default()
            };
        }
        let lower = s.to_lowercase();
        let mut words = lower.split_whitespace();
        let first = words.next().unwrap_or("");
        let rest: String = words.collect::<Vec<_>>().join("");
        let unit = matches!(
            first,
            "slide"
                | "slides"
                | "слайд"
                | "слайды"
                | "notes"
                | "page"
                | "pages"
                | "стр."
                | "стр"
                | "страница"
                | "страницы"
                | "paragraph"
                | "paragraphs"
                | "абзац"
                | "абзацы"
                | "table"
                | "таблица"
                | "line"
                | "lines"
                | "строка"
                | "строки"
        );
        if unit {
            let rest = rest.split("row").next().unwrap_or("");
            let mut nums = rest
                .split(['-', '–', ':'])
                .filter_map(|n| n.trim().parse::<u32>().ok());
            let from = nums.next();
            let to = nums.next().or(from);
            return Selector {
                from,
                to,
                ..Default::default()
            };
        }
        if is_a1_range(s) {
            return Selector {
                range: Some(s.to_string()),
                ..Default::default()
            };
        }
        Selector {
            sheet: Some(s.to_string()),
            ..Default::default()
        }
    }

    /// Whether the block is selected.
    pub fn matches(&self, b: &Block) -> bool {
        if let Some(want) = &self.sheet {
            let sheet = match &b.locator {
                Locator::Sheet { sheet } => Some(sheet),
                Locator::Cells { sheet, .. } => sheet.as_ref(),
                _ => None,
            };
            if !sheet.is_some_and(|s| s.to_lowercase() == want.to_lowercase()) {
                return false;
            }
        }
        if let Some(range) = &self.range {
            let Some(want) = parse_range(range) else {
                return false;
            };
            match &b.locator {
                Locator::Cells { range, .. } => match parse_range(range) {
                    Some(have) => {
                        if !overlaps(want, have) {
                            return false;
                        }
                    }
                    None => return false,
                },
                Locator::Sheet { .. } => {}
                _ => return false,
            }
        }
        if self.from.is_some() || self.to.is_some() {
            let Some(n) = b.locator.number() else {
                return false;
            };
            let end = match &b.locator {
                Locator::Lines { end, .. } => *end,
                _ => n,
            };
            if self.from.is_some_and(|f| end < f) || self.to.is_some_and(|t| n > t) {
                return false;
            }
        }
        true
    }
}

/// Column letters → 0-based index (`A` → 0, `AA` → 26).
pub fn col_index(letters: &str) -> Option<u32> {
    if letters.is_empty() || letters.len() > 3 {
        return None;
    }
    letters
        .chars()
        .try_fold(0u32, |acc, c| {
            c.is_ascii_alphabetic()
                .then(|| acc * 26 + (c.to_ascii_uppercase() as u32 - 'A' as u32 + 1))
        })
        .map(|n| n - 1)
}

/// 0-based column index → letters.
pub fn col_name(mut i: u32) -> String {
    let mut s = Vec::new();
    loop {
        s.push((b'A' + (i % 26) as u8) as char);
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    s.iter().rev().collect()
}

/// `B12` for 0-based row and column.
pub fn cell_name(row: u32, col: u32) -> String {
    format!("{}{}", col_name(col), row + 1)
}

/// `B12` → (row 11, col 1), 0-based.
pub fn parse_cell(s: &str) -> Option<(u32, u32)> {
    let s = s.trim().replace('$', "");
    let split = s.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = s.split_at(split);
    let row: u32 = digits.parse().ok()?;
    (row >= 1).then_some((row - 1, col_index(letters)?))
}

/// `A2:D10` (or one cell) → ((r1, c1), (r2, c2)), 0-based, normalized.
pub fn parse_range(s: &str) -> Option<((u32, u32), (u32, u32))> {
    let (a, b) = s.split_once(':').unwrap_or((s, s));
    let (r1, c1) = parse_cell(a)?;
    let (r2, c2) = parse_cell(b)?;
    Some(((r1.min(r2), c1.min(c2)), (r1.max(r2), c1.max(c2))))
}

fn is_a1_range(s: &str) -> bool {
    parse_range(s).is_some()
}

fn overlaps(a: ((u32, u32), (u32, u32)), b: ((u32, u32), (u32, u32))) -> bool {
    a.0.0 <= b.1.0 && b.0.0 <= a.1.0 && a.0.1 <= b.1.1 && b.0.1 <= a.1.1
}

/// The cell segments of a spreadsheet row block: `(B12, "1234500")`.
pub fn row_cells(text: &str) -> Vec<(&str, &str)> {
    text.split(" | ")
        .filter_map(|seg| {
            let (addr, val) = seg.split_once(": ")?;
            parse_cell(addr).map(|_| (addr, val))
        })
        .collect()
}

/// The most precise locator for a match of `stems` (query stems from
/// [`lh_memory::similarity::stems`]) in `block`: for a spreadsheet row, the cell holding the
/// most query stems; otherwise the block's own locator.
pub fn refine(block: &Block, stems: &[String]) -> Locator {
    if block.kind == BlockKind::Row
        && let Locator::Cells { sheet, .. } = &block.locator
    {
        let best = row_cells(&block.text)
            .into_iter()
            .map(|(addr, val)| {
                let have = lh_memory::similarity::stems(val);
                let n = stems.iter().filter(|s| have.contains(s)).count();
                (n, addr)
            })
            .filter(|(n, _)| *n > 0)
            .max_by_key(|(n, _)| *n);
        if let Some((_, addr)) = best {
            return Locator::Cells {
                sheet: sheet.clone(),
                range: addr.to_string(),
            };
        }
    }
    block.locator.clone()
}

/// One match of [`search`].
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Match {
    pub locator: Locator,
    pub snippet: String,
    /// Query stems found in the block.
    pub score: usize,
}

/// Find blocks of `doc` matching `query` (RU/EN stems, every block scored by the number of
/// distinct query stems it contains; ties keep document order). At most `limit` matches.
pub fn search(doc: &Document, query: &str, limit: usize) -> Vec<Match> {
    let q = lh_memory::similarity::stems(query);
    let mut q_unique: Vec<String> = Vec::new();
    for s in q {
        if !q_unique.contains(&s) {
            q_unique.push(s);
        }
    }
    if q_unique.is_empty() {
        return vec![];
    }
    let mut hits: Vec<(usize, usize, Match)> = doc
        .blocks
        .iter()
        .enumerate()
        .filter_map(|(i, b)| {
            let have = lh_memory::similarity::stems(&b.text);
            let n = q_unique.iter().filter(|s| have.contains(s)).count();
            (n > 0).then(|| {
                (
                    i,
                    n,
                    Match {
                        locator: refine(b, &q_unique),
                        snippet: snippet(&b.text, &q_unique, 240),
                        score: n,
                    },
                )
            })
        })
        .collect();
    hits.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    hits.into_iter().take(limit).map(|(_, _, m)| m).collect()
}

/// Words of `text` with byte offsets (alphanumeric runs).
pub fn words(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, c) in text.char_indices() {
        if c.is_alphanumeric() {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(s) = start.take() {
            out.push((s, &text[s..i]));
        }
    }
    if let Some(s) = start {
        out.push((s, &text[s..]));
    }
    out
}

/// Byte ranges of the words of `text` whose stem is one of `stems`.
pub fn highlights(text: &str, stems: &[String]) -> Vec<(usize, usize)> {
    words(text)
        .into_iter()
        .filter(|(_, w)| {
            lh_memory::similarity::stems(w)
                .first()
                .is_some_and(|s| stems.contains(s))
        })
        .map(|(i, w)| (i, i + w.len()))
        .collect()
}

/// The line of `text` with the most query stems, cut to about `max` characters around the
/// first match (`…` marks cuts).
pub fn snippet(text: &str, stems: &[String], max: usize) -> String {
    let best = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| (highlights(l, stems).len(), l))
        .max_by(|a, b| a.0.cmp(&b.0).then(std::cmp::Ordering::Greater))
        .map(|(_, l)| l)
        .unwrap_or("");
    cut_around(
        best.trim(),
        highlights(best.trim(), stems).first().map(|h| h.0),
        max,
    )
}

/// `line` cut to about `max` characters, keeping `at` (a byte offset) visible.
pub fn cut_around(line: &str, at: Option<usize>, max: usize) -> String {
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    if chars.len() <= max {
        return line.to_string();
    }
    let at_char = at
        .map(|b| chars.iter().position(|(i, _)| *i >= b).unwrap_or(0))
        .unwrap_or(0);
    let start = at_char.saturating_sub(max / 3);
    let end = (start + max).min(chars.len());
    let start = end.saturating_sub(max);
    let s: String = chars[start..end].iter().map(|(_, c)| c).collect();
    format!(
        "{}{}{}",
        if start > 0 { "…" } else { "" },
        s,
        if end < chars.len() { "…" } else { "" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a1_notation() {
        assert_eq!(col_index("A"), Some(0));
        assert_eq!(col_index("Z"), Some(25));
        assert_eq!(col_index("AA"), Some(26));
        assert_eq!(col_name(0), "A");
        assert_eq!(col_name(26), "AA");
        assert_eq!(col_name(701), "ZZ");
        assert_eq!(cell_name(11, 1), "B12");
        assert_eq!(parse_cell("B12"), Some((11, 1)));
        assert_eq!(parse_cell("$C$3"), Some((2, 2)));
        assert_eq!(parse_range("D10:A2"), Some(((1, 0), (9, 3))));
        assert!(parse_cell("12").is_none());
    }

    #[test]
    fn selector_parsing() {
        assert_eq!(
            Selector::parse("Лист1!B2:D9"),
            Selector {
                sheet: Some("Лист1".into()),
                range: Some("B2:D9".into()),
                ..Default::default()
            }
        );
        let s = Selector::parse("slides 2-4");
        assert_eq!((s.from, s.to), (Some(2), Some(4)));
        let s = Selector::parse("page 7");
        assert_eq!((s.from, s.to), (Some(7), Some(7)));
        assert_eq!(Selector::parse("Итоги").sheet.as_deref(), Some("Итоги"));
        assert_eq!(Selector::parse("A1:C3").range.as_deref(), Some("A1:C3"));
    }

    #[test]
    fn labels_and_citations() {
        let l = Locator::Cells {
            sheet: Some("Лист1".into()),
            range: "B12".into(),
        };
        assert_eq!(
            l.cite(Path::new("/x/Бюджет.xlsx"), Lang::Ru),
            "Бюджет.xlsx, Лист1!B12"
        );
        let p = Locator::Paragraph {
            paragraph: 4,
            section: Some("2. Данные".into()),
        };
        assert_eq!(p.label(Lang::Ru), "§ 2. Данные › абзац 4");
        assert_eq!(Locator::Page { page: 3 }.label(Lang::Ru), "стр. 3");
        assert_eq!(Locator::Page { page: 3 }.key(), "page 3");
    }

    #[test]
    fn snippet_cuts_around_the_match() {
        let stems = lh_memory::similarity::stems("бюджет");
        let long = format!(
            "{} итоговый бюджет {}",
            "слово ".repeat(100),
            "хвост ".repeat(100)
        );
        let s = snippet(&long, &stems, 80);
        assert!(s.contains("бюджет"), "{s}");
        assert!(s.starts_with('…') && s.ends_with('…'), "{s}");
    }
}
