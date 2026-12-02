//! Previews of a document before and after an edit (spec: office-preview; ADR 0004):
//! LibreOffice headless converts the file to PDF, `pdftoppm` (poppler) renders one page to
//! PNG. Little Helper uses its own LibreOffice profile with formulas recalculated on load
//! (`OOXMLRecalcMode=0`; LibreOffice ignores `fullCalcOnLoad` otherwise), converts one file
//! at a time, each in its own folder, kills a conversion after the timeout and checks that the
//! PDF exists (the exit code alone says nothing). Optional: without `soffice` there is no
//! preview, and `lh doctor` says so.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::{Error, Result};

/// Longest conversion before it is killed.
pub const TIMEOUT: Duration = Duration::from_secs(60);
/// Resolution of the PNG page.
pub const DPI: u32 = 80;

/// One conversion at a time (memory on small machines; one profile).
static QUEUE: Mutex<()> = Mutex::new(());

/// The profile setting that makes LibreOffice recalculate formulas on load (OOXML, ODF, XLS).
pub const PROFILE_XCU: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<oor:items xmlns:oor="http://openoffice.org/2001/registry" xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
<item oor:path="/org.openoffice.Office.Calc/Formula/Load"><prop oor:name="OOXMLRecalcMode" oor:op="fuse"><value>0</value></prop></item>
<item oor:path="/org.openoffice.Office.Calc/Formula/Load"><prop oor:name="ODFRecalcMode" oor:op="fuse"><value>0</value></prop></item>
<item oor:path="/org.openoffice.Office.Common/Misc"><prop oor:name="FirstRun" oor:op="fuse"><value>false</value></prop></item>
</oor:items>
"#;

fn search(name: &str, extra: &[&str]) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].map(PathBuf::from));
    dirs.into_iter()
        .map(|d| d.join(name))
        .chain(extra.iter().map(PathBuf::from))
        .find(|p| p.is_file())
}

/// `soffice` on PATH, in the Homebrew/system folders or the macOS application bundle.
pub fn soffice_path() -> Option<PathBuf> {
    search(
        "soffice",
        &["/Applications/LibreOffice.app/Contents/MacOS/soffice"],
    )
}

/// `pdftoppm` (poppler) on PATH or in the Homebrew/system folders.
pub fn pdftoppm_path() -> Option<PathBuf> {
    search("pdftoppm", &[])
}

/// What renders previews.
#[derive(Debug, Clone)]
pub struct Previewer {
    pub soffice: PathBuf,
    pub pdftoppm: Option<PathBuf>,
    /// Little Helper's LibreOffice profile.
    pub profile: PathBuf,
    /// Conversion folders (one per job).
    pub work: PathBuf,
    pub timeout: Duration,
}

/// A rendered page: a PNG, or the PDF when `pdftoppm` is missing.
#[derive(Debug, Clone, PartialEq)]
pub struct Rendered {
    pub file: PathBuf,
    pub png: bool,
}

impl Previewer {
    /// The installed tools with folders under `cache`; `None` without `soffice`.
    pub fn find(cache: &Path) -> Option<Previewer> {
        Some(Previewer::with(soffice_path()?, pdftoppm_path(), cache))
    }

    pub fn with(soffice: PathBuf, pdftoppm: Option<PathBuf>, cache: &Path) -> Previewer {
        Previewer {
            soffice,
            pdftoppm,
            profile: cache.join("office").join("lo-profile"),
            work: cache.join("office").join("preview"),
            timeout: TIMEOUT,
        }
    }

    /// Create the profile with the recalculation settings (once).
    pub fn ensure_profile(&self) -> Result<()> {
        let user = self.profile.join("user");
        let xcu = user.join("registrymodifications.xcu");
        if xcu.exists() {
            return Ok(());
        }
        std::fs::create_dir_all(&user).map_err(|e| crate::read_err(&user, e))?;
        std::fs::write(&xcu, PROFILE_XCU).map_err(|e| crate::read_err(&xcu, e))
    }

    /// Arguments of the conversion of `file` into `out_dir`.
    pub fn convert_args(&self, file: &Path, out_dir: &Path) -> Vec<OsString> {
        let mut profile_url = OsString::from("-env:UserInstallation=file://");
        profile_url.push(self.profile.as_os_str());
        vec![
            profile_url,
            "--headless".into(),
            "--norestore".into(),
            "--nolockcheck".into(),
            "--convert-to".into(),
            "pdf".into(),
            "--outdir".into(),
            out_dir.as_os_str().to_owned(),
            file.as_os_str().to_owned(),
        ]
    }

    /// Render page `page` (1-based) of the document `name` with content `bytes`.
    pub fn render(&self, bytes: &[u8], name: &str, page: u32) -> Result<Rendered> {
        let _turn = QUEUE.lock().unwrap_or_else(|p| p.into_inner());
        self.ensure_profile()?;
        let job = self.work.join(uuid::Uuid::now_v7().simple().to_string());
        std::fs::create_dir_all(&job).map_err(|e| crate::read_err(&job, e))?;
        let src = job.join(name);
        std::fs::write(&src, bytes).map_err(|e| crate::read_err(&src, e))?;
        let stem = Path::new(name)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "doc".into());
        let pdf = job.join(format!("{stem}.pdf"));
        run(
            Command::new(&self.soffice).args(self.convert_args(&src, &job)),
            self.timeout,
            "soffice",
        )?;
        if !pdf.is_file() {
            return Err(Error::Invalid(
                "LibreOffice finished without a PDF (no preview)".into(),
            ));
        }
        let Some(ppm) = &self.pdftoppm else {
            return Ok(Rendered {
                file: pdf,
                png: false,
            });
        };
        let base = job.join("page");
        let p = page.max(1).to_string();
        run(
            Command::new(ppm)
                .args([
                    "-png",
                    "-singlefile",
                    "-r",
                    &DPI.to_string(),
                    "-f",
                    &p,
                    "-l",
                    &p,
                ])
                .arg(&pdf)
                .arg(&base),
            self.timeout,
            "pdftoppm",
        )?;
        let png = job.join("page.png");
        if !png.is_file() {
            return Err(Error::Invalid(format!(
                "pdftoppm made no image of page {p}"
            )));
        }
        Ok(Rendered {
            file: png,
            png: true,
        })
    }

    /// Previews of the same page before and after an edit.
    pub fn before_after(
        &self,
        before: &[u8],
        after: &[u8],
        name: &str,
        page: u32,
    ) -> Result<(Rendered, Rendered)> {
        Ok((
            self.render(before, name, page)?,
            self.render(after, name, page)?,
        ))
    }
}

/// Run a command with a time limit (killed when it is over); output is discarded.
fn run(cmd: &mut Command, timeout: Duration, what: &str) -> Result<()> {
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| Error::Invalid(format!("cannot start {what}: {e}")))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return Ok(()),
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::Timeout(timeout));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(Error::Invalid(format!("{what}: {e}"))),
        }
    }
}

/// Page to preview for a change locator: the slide of `slide N …`, else the first page.
pub fn page_of(locator: &str) -> u32 {
    locator
        .strip_prefix("slide ")
        .and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next())
        .and_then(|n| n.parse().ok())
        .unwrap_or(1)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    // fake soffice: writes <outdir>/<stem>.pdf; fake pdftoppm: writes <base>.png
    const SOFFICE: &str = r#"out=""; src=""; prev=""
for a in "$@"; do
  if [ "$prev" = "--outdir" ]; then out="$a"; fi
  prev="$a"; src="$a"
done
stem=$(basename "$src"); stem="${stem%.*}"
printf '%%PDF-1.4 fake' > "$out/$stem.pdf""#;
    const PDFTOPPM: &str = r#"for a in "$@"; do base="$a"; done
printf 'PNG' > "$base.png""#;

    #[test]
    fn preview_renders_before_and_after_with_own_profile() {
        let d = tempfile::tempdir().unwrap();
        let so = script(d.path(), "soffice", SOFFICE);
        let pp = script(d.path(), "pdftoppm", PDFTOPPM);
        let p = Previewer::with(so, Some(pp), &d.path().join("cache"));
        let (a, b) = p.before_after(b"old", b"new", "budget.xlsx", 1).unwrap();
        assert!(a.png && b.png);
        assert!(a.file.is_file() && b.file.is_file());
        assert_ne!(
            a.file.parent(),
            b.file.parent(),
            "each job in its own folder"
        );
        let xcu =
            std::fs::read_to_string(p.profile.join("user/registrymodifications.xcu")).unwrap();
        assert!(xcu.contains("OOXMLRecalcMode"));
        let args = p.convert_args(Path::new("/x/a.xlsx"), Path::new("/o"));
        assert!(
            args[0]
                .to_string_lossy()
                .starts_with("-env:UserInstallation=file://")
        );
        assert!(args[0].to_string_lossy().ends_with("lo-profile"));
    }

    #[test]
    fn preview_without_pdf_is_an_error() {
        let d = tempfile::tempdir().unwrap();
        let so = script(d.path(), "soffice", "exit 0");
        let p = Previewer::with(so, None, &d.path().join("cache"));
        let e = p.render(b"x", "a.docx", 1).unwrap_err();
        assert!(e.to_string().contains("without a PDF"), "{e}");
    }

    #[test]
    fn preview_times_out() {
        let d = tempfile::tempdir().unwrap();
        let so = script(d.path(), "soffice", "sleep 5");
        let mut p = Previewer::with(so, None, &d.path().join("cache"));
        p.timeout = Duration::from_millis(200);
        let t = Instant::now();
        assert!(matches!(
            p.render(b"x", "a.docx", 1),
            Err(Error::Timeout(_))
        ));
        assert!(t.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn preview_without_pdftoppm_gives_the_pdf() {
        let d = tempfile::tempdir().unwrap();
        let so = script(d.path(), "soffice", SOFFICE);
        let p = Previewer::with(so, None, &d.path().join("cache"));
        let r = p.render(b"x", "deck.pptx", 2).unwrap();
        assert!(!r.png && r.file.extension().unwrap() == "pdf");
        assert_eq!(page_of("slide 3 › Title 1"), 3);
        assert_eq!(page_of("Лист1!B3"), 1);
    }
}
