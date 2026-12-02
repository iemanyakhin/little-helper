//! Spreadsheets (XLSX/XLSM, XLS, ODS) through calamine: a summary block per sheet, then one
//! block per row with cell addresses, cached values and formulas
//! (`C12: 4500 (=SUM(C2:C11))`). Files without cached values (some generators write none)
//! show the formula alone.

use std::collections::HashMap;
use std::path::Path;

use calamine::{Data, Reader, open_workbook_auto};

use crate::{Block, BlockKind, Locator, Result, Sink, cell_name, read_err};

pub fn read(path: &Path, sink: &mut Sink) -> Result<()> {
    let mut wb = open_workbook_auto(path).map_err(|e| read_err(path, e))?;
    let names = wb.sheet_names().to_vec();
    for name in names {
        sink.check_time()?;
        if sink.full() {
            break;
        }
        let values = match wb.worksheet_range(&name) {
            Ok(r) => r,
            Err(e) => {
                sink.warnings
                    .push(format!("sheet «{name}» could not be read: {e}"));
                continue;
            }
        };
        let mut formulas: HashMap<(u32, u32), String> = HashMap::new();
        if let Ok(f) = wb.worksheet_formula(&name)
            && let Some((r0, c0)) = f.start()
        {
            for (r, c, v) in f.used_cells() {
                if !v.is_empty() {
                    formulas.insert((r0 + r as u32, c0 + c as u32), v.clone());
                }
            }
        }
        sheet(&name, &values, &formulas, sink)?;
    }
    Ok(())
}

/// A cell value as text: integers without `.0`, dates as ISO dates.
pub fn value_text(d: &Data) -> String {
    match d {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => number(*f),
        Data::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        Data::DateTime(dt) => {
            if dt.is_duration() {
                number(dt.as_f64())
            } else {
                excel_date(dt.as_f64())
            }
        }
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.clone(),
        Data::Error(e) => format!("#{e:?}"),
    }
}

fn number(f: f64) -> String {
    if f.is_finite() && f.fract() == 0.0 && f.abs() < 1e15 {
        format!("{}", f as i64)
    } else {
        // shortest representation that round-trips, then trimmed of float noise
        let s = format!("{:.10}", f);
        let s = s.trim_end_matches('0').trim_end_matches('.');
        s.to_string()
    }
}

/// Excel serial date (1900 system) → `2026-12-02` or `2026-12-02 14:30`.
fn excel_date(serial: f64) -> String {
    let days = serial.floor() as i64;
    let secs = ((serial - serial.floor()) * 86_400.0).round() as i64;
    let base = jiff::civil::date(1899, 12, 30);
    let Ok(date) = base.checked_add(jiff::Span::new().days(days)) else {
        return number(serial);
    };
    if secs == 0 {
        date.to_string()
    } else {
        format!("{} {:02}:{:02}", date, secs / 3600, (secs % 3600) / 60)
    }
}

fn sheet(
    name: &str,
    values: &calamine::Range<Data>,
    formulas: &HashMap<(u32, u32), String>,
    sink: &mut Sink,
) -> Result<()> {
    // the used area covers values and formulas
    let mut cells: std::collections::BTreeMap<u32, Vec<(u32, String)>> = Default::default();
    if let Some((r0, c0)) = values.start() {
        for (r, c, v) in values.used_cells() {
            let (r, c) = (r0 + r as u32, c0 + c as u32);
            let text = value_text(v);
            let f = formulas.get(&(r, c));
            let shown = match (text.is_empty(), f) {
                (true, None) => continue,
                (false, None) => text,
                (false, Some(f)) => format!("{text} (={f})"),
                (true, Some(f)) => format!("={f}"),
            };
            cells.entry(r).or_default().push((c, shown));
        }
    }
    for ((r, c), f) in formulas {
        let row = cells.entry(*r).or_default();
        if !row.iter().any(|(cc, _)| cc == c) {
            row.push((*c, format!("={f}")));
        }
    }
    if cells.is_empty() {
        return Ok(());
    }
    for row in cells.values_mut() {
        row.sort_by_key(|(c, _)| *c);
    }
    let first_row = *cells.keys().next().expect("non-empty");
    let last_row = *cells.keys().last().expect("non-empty");
    let min_col = cells.values().flatten().map(|(c, _)| *c).min().unwrap_or(0);
    let max_col = cells.values().flatten().map(|(c, _)| *c).max().unwrap_or(0);
    let header_cells = &cells[&first_row];
    let header = header_cells
        .iter()
        .map(|(_, v)| v.as_str())
        .collect::<Vec<_>>()
        .join(" | ");
    let header_line = row_text(first_row, header_cells);
    let range = format!(
        "{}:{}",
        cell_name(first_row, min_col),
        cell_name(last_row, max_col)
    );
    let summary = format!(
        "Sheet «{name}»: {range}, {} rows × {} columns; header: {header}; formulas: {}",
        last_row - first_row + 1,
        max_col - min_col + 1,
        formulas.len()
    );
    if !sink.push(Block {
        locator: Locator::Sheet {
            sheet: name.to_string(),
        },
        kind: BlockKind::SheetSummary,
        text: summary,
        context: None,
        unit: format!("sheet:{name}"),
    }) {
        return Ok(());
    }
    for (r, row) in &cells {
        let (Some(first), Some(last)) = (row.first(), row.last()) else {
            continue;
        };
        let range = if first.0 == last.0 {
            cell_name(*r, first.0)
        } else {
            format!("{}:{}", cell_name(*r, first.0), cell_name(*r, last.0))
        };
        let ok = sink.push(Block {
            locator: Locator::Cells {
                sheet: Some(name.to_string()),
                range,
            },
            kind: BlockKind::Row,
            text: row_text(*r, row),
            context: (*r != first_row).then(|| header_line.clone()),
            unit: format!("sheet:{name}"),
        });
        if !ok {
            break;
        }
        if r.is_multiple_of(500) {
            sink.check_time()?;
        }
    }
    Ok(())
}

/// `A12: Итого | B12: 1234500`.
pub fn row_text(row: u32, cells: &[(u32, String)]) -> String {
    cells
        .iter()
        .map(|(c, v)| format!("{}: {}", cell_name(row, *c), v.replace(['\n', '\r'], " ")))
        .collect::<Vec<_>>()
        .join(" | ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_dates() {
        assert_eq!(number(1234500.0), "1234500");
        assert_eq!(number(0.25), "0.25");
        assert_eq!(number(289.916_666_666_7), "289.9166666667");
        assert_eq!(excel_date(46358.0), "2026-12-02");
        assert_eq!(excel_date(46358.5), "2026-12-02 12:00");
    }
}
