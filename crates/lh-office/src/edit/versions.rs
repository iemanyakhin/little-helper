//! Applying a planned edit and undoing it. Each applied edit is a version folder
//! `<dir>/<id>/` holding the previous file (`before.<ext>`) and `version.json` (path, time,
//! operations, diff, BLAKE3 of the file before and after). The new file is written to a
//! temporary file next to the original, read back with the document reader, and renamed over
//! the original (atomic on one file system; permissions kept).

use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{Change, Op, Plan, plan_bytes, read_file};
use crate::{Error, Format, Limits, Result};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Version {
    pub id: String,
    /// The edited file.
    pub path: PathBuf,
    /// When the edit was applied (RFC 3339, UTC).
    pub created: String,
    pub ops: Vec<Op>,
    pub changes: Vec<Change>,
    /// Package parts rewritten by the edit.
    pub parts: Vec<String>,
    pub before_hash: String,
    pub after_hash: String,
    /// The previous file, kept for undo.
    pub saved: PathBuf,
    /// When the edit was undone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undone: Option<String>,
}

pub struct Versions {
    dir: PathBuf,
}

fn hash(b: &[u8]) -> String {
    blake3::hash(b).to_hex().to_string()
}

fn io(path: &Path, e: impl std::fmt::Display) -> Error {
    crate::read_err(path, e)
}

fn now() -> String {
    jiff::Timestamp::now().to_string()
}

impl Versions {
    pub fn new(dir: impl Into<PathBuf>) -> Versions {
        Versions { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Plan and apply `ops` to `path`; the previous file is kept as a version.
    pub fn apply(&self, path: &Path, ops: &[Op]) -> Result<Version> {
        let format = Format::from_path(path)
            .ok_or_else(|| Error::Unsupported(path.display().to_string()))?;
        super::validate(format, ops)?;
        let original = read_file(path)?;
        let plan = plan_bytes(format, original.clone(), ops)?;
        self.commit(path, ops, &original, plan)
    }

    /// Apply a plan made from `original` (the file's bytes when it was planned).
    pub fn commit(&self, path: &Path, ops: &[Op], original: &[u8], plan: Plan) -> Result<Version> {
        let id = uuid::Uuid::now_v7().simple().to_string();
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default();
        let vdir = self.dir.join(&id);
        std::fs::create_dir_all(&vdir).map_err(|e| io(&vdir, e))?;
        let saved = vdir.join(format!("before.{ext}"));
        std::fs::write(&saved, original).map_err(|e| io(&saved, e))?;
        let version = Version {
            id,
            path: path.to_path_buf(),
            created: now(),
            ops: ops.to_vec(),
            changes: plan.changes.clone(),
            parts: plan.parts.clone(),
            before_hash: hash(original),
            after_hash: hash(&plan.bytes),
            saved,
            undone: None,
        };
        let res = replace(path, &plan.bytes, Some(&version.before_hash), plan.format);
        if let Err(e) = res {
            let _ = std::fs::remove_dir_all(&vdir);
            return Err(e);
        }
        self.save(&version)?;
        Ok(version)
    }

    fn save(&self, v: &Version) -> Result<()> {
        let p = self.dir.join(&v.id).join("version.json");
        let json = serde_json::to_vec_pretty(v).map_err(|e| io(&p, e))?;
        std::fs::write(&p, json).map_err(|e| io(&p, e))
    }

    /// Every version, newest first.
    pub fn list(&self) -> Vec<Version> {
        let mut out: Vec<Version> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|d| std::fs::read(d.path().join("version.json")).ok())
            .filter_map(|b| serde_json::from_slice(&b).ok())
            .collect();
        out.sort_by(|a, b| b.id.cmp(&a.id));
        out
    }

    /// A version by id or unique id prefix (at least 4 characters).
    pub fn get(&self, id: &str) -> Result<Version> {
        let id = id.trim();
        if id.len() < 4 {
            return Err(Error::Invalid(
                "give at least 4 characters of the version id".into(),
            ));
        }
        let found: Vec<Version> = self
            .list()
            .into_iter()
            .filter(|v| v.id.starts_with(id))
            .collect();
        match found.len() {
            0 => Err(Error::Invalid(format!("no version {id}"))),
            1 => Ok(found.into_iter().next().expect("one")),
            n => Err(Error::Invalid(format!(
                "{n} versions start with {id}; give more characters"
            ))),
        }
    }

    /// The newest version of `path` that is not undone.
    pub fn last_for(&self, path: &Path) -> Option<Version> {
        self.list()
            .into_iter()
            .find(|v| v.path == path && v.undone.is_none())
    }

    /// Put back the file as it was before version `id`. Refused when the file changed since
    /// the edit (unless `force`; the current file is then kept as `current.<ext>`).
    pub fn undo(&self, id: &str, force: bool) -> Result<Version> {
        let mut v = self.get(id)?;
        if v.undone.is_some() {
            return Err(Error::Invalid(format!(
                "version {} is already undone",
                v.id
            )));
        }
        let previous = std::fs::read(&v.saved).map_err(|e| io(&v.saved, e))?;
        if hash(&previous) != v.before_hash {
            return Err(Error::Invalid(format!(
                "the kept copy {} is damaged",
                v.saved.display()
            )));
        }
        let current = std::fs::read(&v.path).ok();
        let changed = current.as_deref().map(hash) != Some(v.after_hash.clone());
        if changed && !force {
            return Err(Error::Invalid(format!(
                "{} changed after the edit; undo would lose those changes (use force to keep them as a copy)",
                v.path.display()
            )));
        }
        if changed && let Some(c) = &current {
            let ext = v
                .path
                .extension()
                .map(|e| e.to_string_lossy().into_owned())
                .unwrap_or_default();
            let keep = self.dir.join(&v.id).join(format!("current.{ext}"));
            std::fs::write(&keep, c).map_err(|e| io(&keep, e))?;
        }
        let format = Format::from_path(&v.path)
            .ok_or_else(|| Error::Unsupported(v.path.display().to_string()))?;
        replace(&v.path, &previous, None, format)?;
        v.undone = Some(now());
        self.save(&v)?;
        Ok(v)
    }
}

/// Write `bytes` over `path` atomically: temporary file in the same folder, read back with the
/// document reader, check that the file still has `expect_hash`, rename.
fn replace(path: &Path, bytes: &[u8], expect_hash: Option<&str>, format: Format) -> Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(
        ".{name}.lh-tmp-{}.{ext}",
        uuid::Uuid::now_v7().simple()
    ));
    let res = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| io(&tmp, e))?;
        f.write_all(bytes).map_err(|e| io(&tmp, e))?;
        f.sync_all().map_err(|e| io(&tmp, e))?;
        drop(f);
        if let Ok(m) = std::fs::metadata(path) {
            std::fs::set_permissions(&tmp, m.permissions()).map_err(|e| io(&tmp, e))?;
        }
        crate::read_now(&tmp, format, &Limits::default())
            .map_err(|e| Error::Invalid(format!("the edited file does not read back: {e}")))?;
        if let Some(h) = expect_hash {
            let now = std::fs::read(path).map_err(|e| io(path, e))?;
            if hash(&now) != h {
                return Err(Error::Invalid(format!(
                    "{} changed while the edit was prepared; nothing was written",
                    path.display()
                )));
            }
        }
        std::fs::rename(&tmp, path).map_err(|e| io(path, e))
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}
