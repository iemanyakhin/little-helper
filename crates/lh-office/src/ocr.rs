//! Text recognition (OCR) for images and PDF pages without a text layer (change
//! fix-known-issues-2026-12, design §5).
//!
//! Engines, first available wins:
//! - **macOS: Apple Vision** (`VNRecognizeTextRequest`, Russian and English) through the
//!   JavaScript-for-Automation bridge of `/usr/bin/osascript`. It ships with every Mac, needs no
//!   build step, no `unsafe` code and no permission, and runs in a child process with a time
//!   limit (a crash or hang cannot take the reader down). PDF pages are rendered with PDFKit.
//! - **Tesseract** (`tesseract` on `PATH` or in the Homebrew/system folders), `rus+eng` when the
//!   Russian data is installed. PDF pages are rendered with `pdftoppm` (poppler); without it
//!   only images are recognized.
//!
//! `LH_OCR=off` turns recognition off, `LH_OCR=tesseract` skips Vision.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Environment switch: `off`, `tesseract`, or unset (automatic).
pub const OCR_ENV: &str = "LH_OCR";

/// Most PDF pages recognized in one read.
pub const MAX_OCR_PAGES: usize = 50;

/// Image file extensions read through OCR.
pub const IMAGE_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "tif", "tiff", "heic", "bmp", "gif", "webp",
];

/// A text recognition engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Engine {
    /// Apple Vision via `osascript` (macOS).
    Vision { osascript: PathBuf },
    /// Tesseract; `pdftoppm` renders PDF pages when present.
    Tesseract {
        tesseract: PathBuf,
        pdftoppm: Option<PathBuf>,
    },
}

impl Engine {
    /// Name for warnings and `lh doctor`.
    pub fn name(&self) -> &'static str {
        match self {
            Engine::Vision { .. } => "Apple Vision",
            Engine::Tesseract { .. } => "Tesseract",
        }
    }

    /// Whether PDF pages can be recognized (not only images).
    pub fn reads_pdf(&self) -> bool {
        match self {
            Engine::Vision { .. } => true,
            Engine::Tesseract { pdftoppm, .. } => pdftoppm.is_some(),
        }
    }
}

/// Executable `name` on `PATH` or in the usual Homebrew/system folders (a service has a short
/// `PATH`).
pub fn find_tool(name: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from));
    dirs.into_iter().map(|d| d.join(name)).find(|p| p.is_file())
}

/// The engine on this machine (see the module docs), `None` when there is none or
/// `LH_OCR=off`.
pub fn engine() -> Option<Engine> {
    let mode = std::env::var(OCR_ENV).unwrap_or_default();
    choose(
        &mode,
        cfg!(target_os = "macos"),
        Path::new("/usr/bin/osascript")
            .is_file()
            .then(|| PathBuf::from("/usr/bin/osascript")),
        find_tool("tesseract"),
        find_tool("pdftoppm"),
    )
}

/// [`engine`] from explicit inputs (unit-tested on any OS).
pub fn choose(
    mode: &str,
    macos: bool,
    osascript: Option<PathBuf>,
    tesseract: Option<PathBuf>,
    pdftoppm: Option<PathBuf>,
) -> Option<Engine> {
    match mode.trim().to_ascii_lowercase().as_str() {
        "off" | "0" | "false" | "no" => return None,
        "tesseract" => {}
        _ => {
            if macos && let Some(osascript) = osascript {
                return Some(Engine::Vision { osascript });
            }
        }
    }
    tesseract.map(|tesseract| Engine::Tesseract {
        tesseract,
        pdftoppm,
    })
}

/// The message when an image cannot be read for lack of an engine.
pub fn no_engine_hint() -> &'static str {
    "no text recognition (OCR) engine: on macOS Apple Vision is used through /usr/bin/osascript; elsewhere install tesseract (e.g. `sudo apt install tesseract-ocr tesseract-ocr-rus`), and poppler-utils for scanned PDFs"
}

/// JXA program: `osascript -l JavaScript <file> <path> [pages]`; prints the text of each page
/// (PDF: the 1-based `pages`, comma-separated; image: one page) separated by form feeds.
const VISION_JS: &str = r#"
ObjC.import('Foundation'); ObjC.import('Vision'); ObjC.import('PDFKit'); ObjC.import('AppKit');
function recognize(handler) {
  const req = $.VNRecognizeTextRequest.alloc.init;
  req.recognitionLevel = 0;
  req.usesLanguageCorrection = true;
  req.recognitionLanguages = $(['ru-RU', 'en-US']);
  if (!handler.performRequestsError($([req]), null)) throw new Error('Vision could not recognize text');
  const res = req.results; const lines = [];
  for (let i = 0; i < res.count; i++) {
    const c = res.objectAtIndex(i).topCandidates(1);
    if (c.count > 0) lines.push(c.objectAtIndex(0).string.js);
  }
  return lines.join('\n');
}
function run(argv) {
  const path = argv[0];
  const url = $.NSURL.fileURLWithPath(path);
  const out = [];
  if (argv.length > 1) {
    const doc = $.PDFDocument.alloc.initWithURL(url);
    if (doc.isNil()) throw new Error('PDFKit cannot open the file');
    for (const p of argv[1].split(',')) {
      const i = parseInt(p) - 1;
      if (isNaN(i) || i < 0 || i >= doc.pageCount) { out.push(''); continue; }
      const page = doc.pageAtIndex(i);
      const b = page.boundsForBox(0);
      const img = page.thumbnailOfSizeForBox($.NSMakeSize(b.size.width * 2, b.size.height * 2), 0);
      out.push(recognize($.VNImageRequestHandler.alloc.initWithDataOptions(img.TIFFRepresentation, $({}))));
    }
  } else {
    out.push(recognize($.VNImageRequestHandler.alloc.initWithURLOptions(url, $({}))));
  }
  return out.join('\f');
}
"#;

/// Run `cmd`, killing it after `budget`; stdout when it exits successfully.
fn run_with_budget(mut cmd: Command, budget: Duration) -> Result<Vec<u8>, String> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let mut out = child.stdout.take().ok_or("no stdout")?;
    let mut err = child.stderr.take().ok_or("no stderr")?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = std::io::Read::read_to_end(&mut out, &mut buf);
        buf
    });
    let err_reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = std::io::Read::read_to_end(&mut err, &mut buf);
        buf
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let buf = reader.join().unwrap_or_default();
                let e = err_reader.join().unwrap_or_default();
                return if status.success() {
                    Ok(buf)
                } else {
                    Err(String::from_utf8_lossy(&e).trim().to_string())
                };
            }
            Ok(None) if start.elapsed() < budget => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("text recognition took longer than {budget:?}"));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

fn vision(
    osascript: &Path,
    path: &Path,
    pages: Option<&[u32]>,
    budget: Duration,
) -> Result<Vec<String>, String> {
    let mut script = tempfile::Builder::new()
        .prefix("lh-ocr")
        .suffix(".js")
        .tempfile()
        .map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut script, VISION_JS.as_bytes()).map_err(|e| e.to_string())?;
    let mut cmd = Command::new(osascript);
    cmd.args(["-l", "JavaScript"]).arg(script.path()).arg(path);
    if let Some(p) = pages {
        let list: Vec<String> = p.iter().map(u32::to_string).collect();
        cmd.arg(list.join(","));
    }
    let out = run_with_budget(cmd, budget)?;
    let text = String::from_utf8_lossy(&out);
    // osascript ends the result with a newline
    let text = text.strip_suffix('\n').unwrap_or(&text);
    Ok(text.split('\u{c}').map(str::to_string).collect())
}

/// `rus+eng` when the Russian data is installed, else `eng`.
fn tesseract_langs(tesseract: &Path) -> &'static str {
    let mut cmd = Command::new(tesseract);
    cmd.arg("--list-langs");
    match run_with_budget(cmd, Duration::from_secs(10)) {
        Ok(out)
            if String::from_utf8_lossy(&out)
                .lines()
                .any(|l| l.trim() == "rus") =>
        {
            "rus+eng"
        }
        _ => "eng",
    }
}

fn tesseract_image(
    tesseract: &Path,
    langs: &str,
    image: &Path,
    budget: Duration,
) -> Result<String, String> {
    let mut cmd = Command::new(tesseract);
    cmd.arg(image).arg("-").args(["-l", langs]);
    run_with_budget(cmd, budget).map(|o| String::from_utf8_lossy(&o).into_owned())
}

/// Recognize the text of an image: one string.
pub fn image(engine: &Engine, path: &Path, budget: Duration) -> Result<String, String> {
    match engine {
        Engine::Vision { osascript } => vision(osascript, path, None, budget)
            .map(|mut p| p.drain(..).next().unwrap_or_default()),
        Engine::Tesseract { tesseract, .. } => {
            tesseract_image(tesseract, tesseract_langs(tesseract), path, budget)
        }
    }
}

/// Recognize the given 1-based pages of a PDF: one string per requested page.
pub fn pdf_pages(
    engine: &Engine,
    path: &Path,
    pages: &[u32],
    budget: Duration,
) -> Result<Vec<String>, String> {
    let start = Instant::now();
    let left = || budget.saturating_sub(start.elapsed());
    match engine {
        Engine::Vision { osascript } => {
            let mut v = vision(osascript, path, Some(pages), budget)?;
            v.resize(pages.len(), String::new());
            Ok(v)
        }
        Engine::Tesseract {
            tesseract,
            pdftoppm: Some(pdftoppm),
        } => {
            let langs = tesseract_langs(tesseract);
            let dir = tempfile::Builder::new()
                .prefix("lh-ocr")
                .tempdir()
                .map_err(|e| e.to_string())?;
            let mut out = Vec::new();
            for p in pages {
                let prefix = dir.path().join(format!("p{p}"));
                let mut cmd = Command::new(pdftoppm);
                cmd.args(["-r", "200", "-png", "-singlefile", "-f"])
                    .arg(p.to_string())
                    .arg("-l")
                    .arg(p.to_string())
                    .arg(path)
                    .arg(&prefix);
                run_with_budget(cmd, left())?;
                let png = prefix.with_extension("png");
                out.push(tesseract_image(tesseract, langs, &png, left())?);
                let _ = std::fs::remove_file(png);
            }
            Ok(out)
        }
        Engine::Tesseract { pdftoppm: None, .. } => {
            Err("rendering PDF pages for Tesseract needs pdftoppm (poppler-utils)".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_choice() {
        let osa = || Some(PathBuf::from("/usr/bin/osascript"));
        let tess = || Some(PathBuf::from("/usr/bin/tesseract"));
        let ppm = || Some(PathBuf::from("/usr/bin/pdftoppm"));
        assert_eq!(
            choose("", true, osa(), tess(), ppm()).unwrap().name(),
            "Apple Vision"
        );
        assert_eq!(
            choose("tesseract", true, osa(), tess(), ppm())
                .unwrap()
                .name(),
            "Tesseract"
        );
        assert!(choose("off", true, osa(), tess(), ppm()).is_none());
        let linux = choose("", false, osa(), tess(), None).unwrap();
        assert_eq!(linux.name(), "Tesseract");
        assert!(!linux.reads_pdf(), "no pdftoppm: images only");
        assert!(choose("", false, None, None, ppm()).is_none());
        assert!(no_engine_hint().contains("tesseract"));
    }
}
