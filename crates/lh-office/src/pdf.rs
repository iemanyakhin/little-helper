//! PDF text per page: pdf-extract (pure Rust, on lopdf); when it fails or finds no text and
//! `pdftotext` (poppler) is installed, that is tried instead. Scanned pages without a text
//! layer give no text (OCR is a later change). Each page becomes paragraph blocks.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use crate::{Block, BlockKind, Error, Locator, Result, Sink};

/// Largest paragraph block; longer runs of text are split on line boundaries.
const PARA_CHARS: usize = 1500;

pub fn read(path: &Path, sink: &mut Sink) -> Result<()> {
    let pages = match extract(path) {
        Ok(p) if p.iter().any(|t| !t.trim().is_empty()) => p,
        first => match pdftotext(path, sink.remaining()) {
            Some(p) => p,
            None => first?,
        },
    };
    for (i, text) in pages.iter().enumerate() {
        sink.check_time()?;
        if !page(i as u32 + 1, text, sink) {
            break;
        }
    }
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
fn page(n: u32, text: &str, sink: &mut Sink) -> bool {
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
            locator: Locator::Page { page: n },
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
