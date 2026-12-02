//! Shifting A1 references in spreadsheet formulas when rows are inserted or deleted, the way
//! Excel does: references at or below the insertion point move down, references to deleted
//! rows become `#REF!`, ranges that lose some of their rows shrink.
//!
//! The tokenizer knows string literals, quoted and unquoted sheet prefixes (`'Q 4'!A1`,
//! `Лист1!A1`), cell references with `$`, ranges (`A1:B2`), whole-row ranges (`2:5`),
//! function names (`LOG10(` is not a reference) and structured references (`T[Col]`, copied).

/// A row operation on one sheet (rows are 1-based).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowOp {
    Insert { at: u32, count: u32 },
    Delete { at: u32, count: u32 },
}

pub const MAX_ROW: u32 = 1_048_576;
const MAX_COL: u32 = 16_384;

impl RowOp {
    /// New number of a single row; `None` when it was deleted.
    pub fn row(self, r: u32) -> Option<u32> {
        match self {
            RowOp::Insert { at, count } => Some(if r >= at { r + count } else { r }),
            RowOp::Delete { at, count } => {
                if r < at {
                    Some(r)
                } else if r < at + count {
                    None
                } else {
                    Some(r - count)
                }
            }
        }
    }

    /// New bounds of a row span; `None` when every row of it was deleted.
    pub fn span(self, r1: u32, r2: u32) -> Option<(u32, u32)> {
        match self {
            RowOp::Insert { .. } => Some((self.row(r1)?, self.row(r2)?)),
            RowOp::Delete { at, count } => {
                let end = at + count; // first row after the deleted block
                if r1 >= at && r2 < end {
                    return None;
                }
                let n1 = if r1 < at {
                    r1
                } else if r1 < end {
                    at
                } else {
                    r1 - count
                };
                let n2 = if r2 < at {
                    r2
                } else if r2 < end {
                    at - 1
                } else {
                    r2 - count
                };
                Some((n1, n2))
            }
        }
    }
}

/// Which references a formula's shift applies to.
pub struct Scope<'a> {
    /// Name of the sheet whose rows change.
    pub sheet: &'a str,
    /// The formula is on that sheet, so unqualified references point to it.
    pub on_sheet: bool,
}

#[derive(Debug, Clone, Copy)]
struct CellRef {
    col_abs: bool,
    col: u32,
    row_abs: bool,
    row: u32,
}

fn col_letters(mut i: u32) -> String {
    crate::col_name({
        i -= 1;
        i
    })
}

fn parse_ref(s: &str) -> Option<CellRef> {
    let b = s.as_bytes();
    let mut i = 0;
    let col_abs = b.first() == Some(&b'$');
    if col_abs {
        i += 1;
    }
    let cs = i;
    while i < b.len() && b[i].is_ascii_alphabetic() {
        i += 1;
    }
    let letters = &s[cs..i];
    if letters.is_empty() || letters.len() > 3 {
        return None;
    }
    let row_abs = b.get(i) == Some(&b'$');
    if row_abs {
        i += 1;
    }
    let rs = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i != b.len() || rs == i || b[rs] == b'0' {
        return None;
    }
    let row: u32 = s[rs..].parse().ok()?;
    let col = crate::col_index(letters)? + 1;
    (row <= MAX_ROW && col <= MAX_COL).then_some(CellRef {
        col_abs,
        col,
        row_abs,
        row,
    })
}

fn show_ref(r: CellRef) -> String {
    format!(
        "{}{}{}{}",
        if r.col_abs { "$" } else { "" },
        col_letters(r.col),
        if r.row_abs { "$" } else { "" },
        r.row
    )
}

/// `5` or `$5` → (absolute, row).
fn parse_row(s: &str) -> Option<(bool, u32)> {
    let (abs, d) = match s.strip_prefix('$') {
        Some(d) => (true, d),
        None => (false, s),
    };
    if d.is_empty() || !d.bytes().all(|c| c.is_ascii_digit()) || d.starts_with('0') {
        return None;
    }
    let r: u32 = d.parse().ok()?;
    (r <= MAX_ROW).then_some((abs, r))
}

fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$' || c == '.' || c == '\\'
}

/// Shift the references of `formula` (without the leading `=`) that point to `scope.sheet`.
pub fn shift(formula: &str, scope: &Scope, op: RowOp) -> String {
    let chars: Vec<char> = formula.chars().collect();
    let mut out = String::with_capacity(formula.len() + 8);
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '"' {
            let start = i;
            i += 1;
            while i < chars.len() {
                if chars[i] == '"' {
                    if chars.get(i + 1) == Some(&'"') {
                        i += 2;
                        continue;
                    }
                    break;
                }
                i += 1;
            }
            i = (i + 1).min(chars.len());
            out.extend(&chars[start..i]);
            continue;
        }
        if c == '[' {
            // structured reference or external workbook index: copy to the matching bracket
            let start = i;
            let mut depth = 0;
            while i < chars.len() {
                match chars[i] {
                    '[' => depth += 1,
                    ']' => {
                        depth -= 1;
                        if depth == 0 {
                            i += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            out.extend(&chars[start..i]);
            continue;
        }
        // a sheet prefix: 'quoted name'! or name!
        let mut sheet: Option<(String, String)> = None; // (raw prefix incl. '!', name)
        let token_start = i;
        if c == '\'' {
            let mut j = i + 1;
            let mut name = String::new();
            while j < chars.len() {
                if chars[j] == '\'' {
                    if chars.get(j + 1) == Some(&'\'') {
                        name.push('\'');
                        j += 2;
                        continue;
                    }
                    break;
                }
                name.push(chars[j]);
                j += 1;
            }
            if chars.get(j + 1) == Some(&'!') {
                let raw: String = chars[i..j + 2].iter().collect();
                sheet = Some((raw, name));
                i = j + 2;
            } else {
                out.extend(&chars[i..(j + 1).min(chars.len())]);
                i = (j + 1).min(chars.len());
                continue;
            }
        } else if ident_char(c) {
            let mut j = i;
            while j < chars.len() && ident_char(chars[j]) {
                j += 1;
            }
            if chars.get(j) == Some(&'!') {
                let name: String = chars[i..j].iter().collect();
                sheet = Some((format!("{name}!"), name));
                i = j + 1;
            }
        } else {
            out.push(c);
            i += 1;
            continue;
        }
        let applies = match &sheet {
            Some((_, name)) => name == scope.sheet,
            None => scope.on_sheet,
        };
        // the reference token (and a range end)
        let mut j = i;
        while j < chars.len() && ident_char(chars[j]) {
            j += 1;
        }
        let first: String = chars[i..j].iter().collect();
        if chars.get(j) == Some(&'(') || chars.get(j) == Some(&'[') {
            // a function name or a table name
            out.extend(&chars[token_start..j]);
            i = j;
            continue;
        }
        let mut second: Option<(String, usize)> = None;
        if chars.get(j) == Some(&':') {
            let mut k = j + 1;
            while k < chars.len() && ident_char(chars[k]) {
                k += 1;
            }
            let s: String = chars[j + 1..k].iter().collect();
            if !s.is_empty() && chars.get(k) != Some(&'(') && chars.get(k) != Some(&'!') {
                second = Some((s, k));
            }
        }
        let prefix = sheet.as_ref().map(|s| s.0.as_str()).unwrap_or("");
        let refd = |x: &str| format!("{prefix}{x}");
        let bad = || format!("{prefix}#REF!");
        // cell or cell range
        if let Some(a) = parse_ref(&first) {
            if let Some((s, end)) = &second
                && let Some(b) = parse_ref(s)
            {
                let text = if applies {
                    let (lo, hi) = (a.row.min(b.row), a.row.max(b.row));
                    match op.span(lo, hi) {
                        Some((n1, n2)) => {
                            let (mut a2, mut b2) = (a, b);
                            if a.row <= b.row {
                                a2.row = n1;
                                b2.row = n2;
                            } else {
                                a2.row = n2;
                                b2.row = n1;
                            }
                            format!("{}:{}", refd(&show_ref(a2)), show_ref(b2))
                        }
                        None => bad(),
                    }
                } else {
                    chars[token_start..*end].iter().collect()
                };
                out.push_str(&text);
                i = *end;
                continue;
            }
            let text = if applies {
                match op.row(a.row) {
                    Some(r) => refd(&show_ref(CellRef { row: r, ..a })),
                    None => bad(),
                }
            } else {
                chars[token_start..j].iter().collect()
            };
            out.push_str(&text);
            i = j;
            continue;
        }
        // whole-row range 2:5
        if let Some((a_abs, a)) = parse_row(&first)
            && let Some((s, end)) = &second
            && let Some((b_abs, b)) = parse_row(s)
        {
            let text = if applies {
                match op.span(a.min(b), a.max(b)) {
                    Some((n1, n2)) => format!(
                        "{prefix}{}{n1}:{}{n2}",
                        if a_abs { "$" } else { "" },
                        if b_abs { "$" } else { "" }
                    ),
                    None => bad(),
                }
            } else {
                chars[token_start..*end].iter().collect()
            };
            out.push_str(&text);
            i = *end;
            continue;
        }
        // anything else (a name, a number, a column range): copy as is
        let end = j.max(token_start + 1);
        out.extend(&chars[token_start..end]);
        i = end;
    }
    out
}

/// Shift a space-separated list of A1 ranges (`sqref`, `ref`); `None` if any range would be
/// deleted entirely.
pub fn shift_sqref(sqref: &str, op: RowOp) -> Option<String> {
    let mut out = Vec::new();
    for part in sqref.split_whitespace() {
        let (a, b) = part.split_once(':').unwrap_or((part, part));
        let (Some(ra), Some(rb)) = (parse_ref(a), parse_ref(b)) else {
            out.push(part.to_string());
            continue;
        };
        let (n1, n2) = op.span(ra.row.min(rb.row), ra.row.max(rb.row))?;
        let a2 = show_ref(CellRef { row: n1, ..ra });
        if part.contains(':') {
            out.push(format!("{a2}:{}", show_ref(CellRef { row: n2, ..rb })));
        } else {
            out.push(a2);
        }
    }
    Some(out.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON: Scope = Scope {
        sheet: "Лист1",
        on_sheet: true,
    };
    const OFF: Scope = Scope {
        sheet: "Лист1",
        on_sheet: false,
    };
    const INS: RowOp = RowOp::Insert { at: 3, count: 2 };
    const DEL: RowOp = RowOp::Delete { at: 3, count: 2 };

    #[test]
    fn insert_shifts_references_below() {
        assert_eq!(shift("SUM(B2:B7)/6", &ON, INS), "SUM(B2:B9)/6");
        assert_eq!(shift("$A$3+A2+B10", &ON, INS), "$A$5+A2+B12");
        assert_eq!(shift("LOG10(A3)", &ON, INS), "LOG10(A5)");
        assert_eq!(shift("\"A3\"&A3", &ON, INS), "\"A3\"&A5");
        assert_eq!(shift("SUM(3:4)", &ON, INS), "SUM(5:6)");
        assert_eq!(shift("SUM(A:A)", &ON, INS), "SUM(A:A)");
    }

    #[test]
    fn sheet_prefixes_decide() {
        assert_eq!(shift("Лист1!B3*2", &OFF, INS), "Лист1!B5*2");
        assert_eq!(shift("Other!B3*2", &ON, INS), "Other!B3*2");
        assert_eq!(shift("B3*2", &OFF, INS), "B3*2");
        let q = Scope {
            sheet: "Q 4",
            on_sheet: false,
        };
        assert_eq!(
            shift("SUM('Q 4'!C2:C9)+'Q 4'!A1", &q, INS),
            "SUM('Q 4'!C2:C11)+'Q 4'!A1"
        );
        assert_eq!(shift("Table1[Col 3]+A3", &ON, INS), "Table1[Col 3]+A5");
    }

    #[test]
    fn delete_makes_ref_errors_and_shrinks_ranges() {
        assert_eq!(shift("A3+A4+A5", &ON, DEL), "#REF!+#REF!+A3");
        assert_eq!(shift("SUM(A2:A10)", &ON, DEL), "SUM(A2:A8)");
        assert_eq!(shift("SUM(A3:A4)", &ON, DEL), "SUM(#REF!)");
        assert_eq!(shift("SUM(A4:A6)", &ON, DEL), "SUM(A3:A4)");
        assert_eq!(shift("Лист1!A3", &OFF, DEL), "Лист1!#REF!");
    }

    #[test]
    fn sqref_lists() {
        assert_eq!(shift_sqref("A1:B2 C3:D9", INS).unwrap(), "A1:B2 C5:D11");
        assert_eq!(shift_sqref("A3:B4", DEL), None);
        assert_eq!(shift_sqref("A2:B6", DEL).unwrap(), "A2:B4");
    }
}
