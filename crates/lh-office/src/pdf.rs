//! PDF text per page: pdf-extract (pure Rust, on lopdf); when it fails or finds no text and
//! `pdftotext` (poppler) is installed, that is tried instead. Pages that still have no text
//! (scans) are recognized with OCR when an engine exists ([`crate::ocr`]) and get
//! [`Locator::OcrPage`] («стр. N (OCR)»). Each page becomes paragraph blocks. Images are read
//! the same way, as one OCR page ([`read_image`]).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::{Block, BlockKind, Error, Locator, Result, Sink};

/// Largest paragraph block; longer runs of text are split on line boundaries.
const PARA_CHARS: usize = 1500;

pub fn read(path: &Path, sink: &mut Sink) -> Result<()> {
    let extracted = match extract(path) {
        Ok(p) if p.iter().any(|t| !t.trim().is_empty()) => Ok(p),
        first => match pdftotext(path, sink.remaining()) {
            Some(p) => Ok(p),
            None => first,
        },
    };
    let mut pages = extracted?;
    let ocr_done = ocr_empty_pages(path, &mut pages, sink);
    for (i, text) in pages.iter().enumerate() {
        sink.check_time()?;
        let n = i as u32 + 1;
        let locator = if ocr_done.contains(&n) {
            Locator::OcrPage { page: n }
        } else {
            Locator::Page { page: n }
        };
        if !page(locator, text, sink) {
            break;
        }
    }
    Ok(())
}

/// Recognize the pages without text (at most [`crate::ocr::MAX_OCR_PAGES`]) in place; returns
/// the 1-based pages that got OCR text. Without an engine a warning says so.
fn ocr_empty_pages(path: &Path, pages: &mut [String], sink: &mut Sink) -> Vec<u32> {
    let empty: Vec<u32> = pages
        .iter()
        .enumerate()
        .filter(|(_, t)| t.trim().is_empty())
        .map(|(i, _)| i as u32 + 1)
        .collect();
    if empty.is_empty() {
        return Vec::new();
    }
    let Some(engine) = crate::ocr::engine().filter(|e| e.reads_pdf()) else {
        sink.warnings.push(format!(
            "{} page(s) have no text layer (scans) and were not recognized: {}",
            empty.len(),
            crate::ocr::no_engine_hint()
        ));
        return Vec::new();
    };
    let wanted: Vec<u32> = empty
        .iter()
        .copied()
        .take(crate::ocr::MAX_OCR_PAGES)
        .collect();
    if wanted.len() < empty.len() {
        sink.warnings.push(format!(
            "only the first {} pages without a text layer were recognized (OCR limit)",
            wanted.len()
        ));
    }
    match crate::ocr::pdf_pages(&engine, path, &wanted, sink.remaining()) {
        Ok(texts) => {
            let mut done = Vec::new();
            for (n, t) in wanted.iter().zip(texts) {
                if !t.trim().is_empty() {
                    pages[*n as usize - 1] = t;
                    done.push(*n);
                }
            }
            if !done.is_empty() {
                sink.warnings.push(format!(
                    "text of {} page(s) recognized by OCR ({}); check numbers against the original",
                    done.len(),
                    engine.name()
                ));
            }
            done
        }
        Err(e) => {
            sink.warnings
                .push(format!("text recognition ({}) failed: {e}", engine.name()));
            Vec::new()
        }
    }
}

/// An image through OCR: one page with [`Locator::OcrPage`]; without an engine an error.
pub fn read_image(path: &Path, sink: &mut Sink) -> Result<()> {
    let Some(engine) = crate::ocr::engine() else {
        return Err(Error::Invalid(format!(
            "an image has text only through OCR, and there is {}",
            crate::ocr::no_engine_hint()
        )));
    };
    let text = crate::ocr::image(&engine, path, sink.remaining())
        .map_err(|e| Error::Invalid(format!("text recognition ({}) failed: {e}", engine.name())))?;
    if text.trim().is_empty() {
        sink.warnings
            .push(format!("no text found in the image ({})", engine.name()));
    } else {
        sink.warnings.push(format!(
            "text recognized by OCR ({}); check numbers against the original",
            engine.name()
        ));
    }
    page(Locator::OcrPage { page: 1 }, &text, sink);
    Ok(())
}

fn extract(path: &Path) -> Result<Vec<String>> {
    let bytes = std::fs::read(path).map_err(|e| crate::read_err(path, e))?;
    std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem_by_pages(&bytes))
        .map_err(|_| Error::Invalid("the PDF parser failed on this file".into()))?
        .map_err(|e| Error::Invalid(format!("PDF: {e}")))
}

/// `pdftotext` on PATH or in the usual Homebrew/system folders (a service has a short PATH).
pub fn pdftotext_path() -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from));
    dirs.into_iter()
        .map(|d| d.join("pdftotext"))
        .find(|p| p.is_file())
}

/// Pages via `pdftotext -layout` (form feed between pages); `None` when not installed or
/// failed.
fn pdftotext(path: &Path, budget: Duration) -> Option<Vec<String>> {
    let bin = pdftotext_path()?;
    let mut child = Command::new(bin)
        .args(["-enc", "UTF-8", "-layout"])
        .arg(path)
        .arg("-")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut out = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = std::io::Read::read_to_end(&mut out, &mut buf);
        buf
    });
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let buf = reader.join().ok()?;
                if !status.success() {
                    return None;
                }
                let text = String::from_utf8_lossy(&buf);
                let mut pages: Vec<String> = text.split('\u{c}').map(str::to_string).collect();
                if pages.last().is_some_and(|p| p.trim().is_empty()) {
                    pages.pop();
                }
                return Some(pages);
            }
            Ok(None) if start.elapsed() < budget => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// Split a page into paragraphs (blank lines; long ones on line boundaries).
fn page(locator: Locator, text: &str, sink: &mut Sink) -> bool {
    let n = locator.page_number().unwrap_or(1);
    let mut paras: Vec<String> = Vec::new();
    let mut cur = String::new();
    for line in text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            if !cur.is_empty() {
                paras.push(std::mem::take(&mut cur));
            }
            continue;
        }
        if cur.chars().count() + line.chars().count() > PARA_CHARS && !cur.is_empty() {
            paras.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push('\n');
        }
        cur.push_str(&line);
    }
    if !cur.is_empty() {
        paras.push(cur);
    }
    for p in paras {
        let ok = sink.push(Block {
            locator: locator.clone(),
            kind: BlockKind::Page,
            text: p,
            context: None,
            unit: format!("page:{n}"),
        });
        if !ok {
            return false;
        }
    }
    true
}
