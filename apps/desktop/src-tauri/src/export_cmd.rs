//! Saving exports from the webview (spec: chat-diagrams, "Diagram toolbar and export"): a
//! diagram as SVG or PNG goes to the Downloads folder under a free name and is shown in the
//! file manager. Only these two extensions, only a plain file name: the webview cannot choose
//! the folder.

use std::path::{Path, PathBuf};

use base64::Engine;

use crate::core::{CmdError, Result};

/// Extensions the webview may save.
pub const EXTENSIONS: &[&str] = &["svg", "png"];

/// Longest file stem kept, in characters.
const STEM_MAX: usize = 80;

/// `name` reduced to a safe file name with an allowed extension.
pub fn safe_name(name: &str) -> Result<(String, String)> {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name).trim();
    let (stem, ext) = base
        .rsplit_once('.')
        .ok_or_else(|| CmdError::new("invalid_request", "the file name has no extension"))?;
    let ext = ext.to_ascii_lowercase();
    if !EXTENSIONS.contains(&ext.as_str()) {
        return Err(CmdError::new(
            "invalid_request",
            format!("only {} can be saved", EXTENSIONS.join(", ")),
        ));
    }
    let clean: String = stem
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|') {
                ' '
            } else {
                c
            }
        })
        .collect();
    let mut stem: String = clean
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_start_matches('.')
        .chars()
        .take(STEM_MAX)
        .collect();
    if stem.trim().is_empty() {
        stem = "diagram".into();
    }
    Ok((stem.trim().to_string(), ext))
}

/// Write `contents` (base64 when `base64`) to `dir/<name>`, or `dir/<stem> (2).<ext>` and so
/// on when taken; the path written.
pub fn save_in(dir: &Path, name: &str, contents: &str, base64: bool) -> Result<PathBuf> {
    let (stem, ext) = safe_name(name)?;
    let bytes = if base64 {
        let data = contents.split_once(";base64,").map_or(contents, |(_, d)| d);
        base64::engine::general_purpose::STANDARD
            .decode(data.trim())
            .map_err(|e| CmdError::new("invalid_request", format!("bad base64: {e}")))?
    } else {
        contents.as_bytes().to_vec()
    };
    std::fs::create_dir_all(dir)
        .map_err(|e| CmdError::new("failed", format!("cannot create {}: {e}", dir.display())))?;
    for n in 1..1000 {
        let file = if n == 1 {
            format!("{stem}.{ext}")
        } else {
            format!("{stem} ({n}).{ext}")
        };
        let path = dir.join(file);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                use std::io::Write;
                f.write_all(&bytes).map_err(|e| {
                    CmdError::new("failed", format!("cannot write {}: {e}", path.display()))
                })?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(CmdError::new(
                    "failed",
                    format!("cannot write {}: {e}", path.display()),
                ));
            }
        }
    }
    Err(CmdError::new("failed", "no free file name"))
}

/// Save an export to Downloads and show it in the file manager; the path.
#[tauri::command]
pub async fn save_export(name: String, contents: String, base64: bool) -> Result<String> {
    let dir = lh_platform::paths::downloads_dir(&lh_platform::paths::home());
    let path = save_in(&dir, &name, &contents, base64)?;
    // best effort: the app also names the folder in its message
    let _ = lh_platform::open::open_file(&path, true);
    Ok(path.to_string_lossy().into_owned())
}
