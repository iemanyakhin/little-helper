//! Skills (change add-skills-registry): folders with a `SKILL.md` in the Agent Skills format
//! (agentskills.io), the same format Claude Code, Codex and Hermes Agent read.
//!
//! `SKILL.md` starts with YAML frontmatter between `---` lines: `name` (1–64 lowercase letters,
//! digits and single hyphens) and `description` are required; `license`, `compatibility`,
//! `allowed-tools` and `metadata` are optional; other fields (Hermes `version`, `tags`…) are
//! kept as metadata. The rest of the file is the instructions.
//!
//! The library is a plain folder (`<data>/skills/<name>/`): files are the source of truth, there
//! is no index. Imports copy skill folders from a local folder or a shallow git clone; symlinks
//! inside a skill are never copied or followed, sizes are bounded, and nothing is executed.
//! There is no marketplace and no signing (ADR 0006): the user chooses what to import.

pub mod source;

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use lh_proto::skills::{SkillDetail, SkillInfo, SkillOrigin, SkillProblem};
use serde::Deserialize;

pub use source::{ImportOptions, Source, import};

/// The instructions file of a skill.
pub const SKILL_FILE: &str = "SKILL.md";
/// Where an installed skill came from (written by imports, ignored by other agents).
pub const ORIGIN_FILE: &str = ".lh-origin.json";
pub const MAX_NAME: usize = 64;
pub const MAX_DESCRIPTION: usize = 1024;
/// Largest `SKILL.md`.
pub const MAX_SKILL_MD: u64 = 256 * 1024;
/// Largest file `read_file` returns.
pub const MAX_READ: u64 = 256 * 1024;
/// Most files in one skill.
pub const MAX_FILES: usize = 500;
/// Largest skill folder.
pub const MAX_BYTES: u64 = 20 * 1024 * 1024;
/// How deep a source is searched for `SKILL.md` folders.
pub const MAX_SCAN_DEPTH: usize = 5;
/// Folders never searched or copied.
const SKIP_DIRS: &[&str] = &[".git", "node_modules", "__pycache__", ".venv", "target"];
/// Files never copied.
const SKIP_FILES: &[&str] = &[".DS_Store", ORIGIN_FILE];
/// Script extensions (`has_scripts`).
const SCRIPT_EXT: &[&str] = &[
    "sh", "bash", "zsh", "py", "js", "mjs", "ts", "rb", "pl", "ps1",
];

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    Io(String),
    #[error("{0}")]
    Git(String),
}

impl Error {
    /// API error code.
    pub fn code(&self) -> &'static str {
        match self {
            Error::Invalid(_) => "invalid_request",
            Error::NotFound(_) => "not_found",
            Error::Conflict(_) => "conflict",
            Error::Io(_) => "internal",
            Error::Git(_) => "git_failed",
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn io(p: &Path, e: std::io::Error) -> Error {
    Error::Io(format!("{}: {e}", p.display()))
}

/// The parsed frontmatter of a `SKILL.md`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct Frontmatter {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub compatibility: Option<String>,
    /// A space-separated string (Agent Skills) or a list (some Claude skills).
    #[serde(default, rename = "allowed-tools")]
    pub allowed_tools: Option<serde_json::Value>,
    #[serde(default)]
    pub metadata: Option<serde_json::Value>,
    /// Fields of other agents (`version`, `tags`, `author`…).
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl Frontmatter {
    pub fn allowed_tools(&self) -> Vec<String> {
        match &self.allowed_tools {
            Some(serde_json::Value::String(s)) => s.split_whitespace().map(String::from).collect(),
            Some(serde_json::Value::Array(a)) => a
                .iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// `metadata` plus the fields of other agents, as one object.
    pub fn metadata_object(&self) -> serde_json::Value {
        let mut m = serde_json::Map::new();
        if let Some(serde_json::Value::Object(o)) = &self.metadata {
            m.extend(o.clone());
        }
        for (k, v) in &self.extra {
            m.insert(k.clone(), v.clone());
        }
        serde_json::Value::Object(m)
    }
}

/// Check a skill name: 1–64 characters `a-z`, `0-9` and `-`, no hyphen at either end and no
/// two hyphens in a row (the Agent Skills rule; Claude Code and Codex use the same).
pub fn check_name(name: &str) -> Result<()> {
    let ok = !name.is_empty()
        && name.len() <= MAX_NAME
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains("--");
    if ok {
        Ok(())
    } else {
        Err(Error::Invalid(format!(
            "invalid skill name `{name}`: use 1–{MAX_NAME} lowercase letters, digits and single hyphens"
        )))
    }
}

/// Split a `SKILL.md` into frontmatter and body and validate the required fields.
pub fn parse(text: &str) -> Result<(Frontmatter, String)> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.split_inclusive('\n');
    let first = lines.next().unwrap_or("");
    if first.trim_end() != "---" {
        return Err(Error::Invalid(
            "SKILL.md must start with YAML frontmatter between `---` lines".into(),
        ));
    }
    let mut yaml = String::new();
    let mut offset = first.len();
    let mut closed = false;
    for l in lines {
        offset += l.len();
        if l.trim_end() == "---" {
            closed = true;
            break;
        }
        yaml.push_str(l);
    }
    if !closed {
        return Err(Error::Invalid(
            "SKILL.md frontmatter has no closing `---` line".into(),
        ));
    }
    let fm: Frontmatter = if yaml.trim().is_empty() {
        Frontmatter::default()
    } else {
        serde_norway::from_str(&yaml)
            .map_err(|e| Error::Invalid(format!("SKILL.md frontmatter is not valid YAML: {e}")))?
    };
    check_name(&fm.name).map_err(|e| match fm.name.is_empty() {
        true => Error::Invalid("SKILL.md frontmatter has no `name`".into()),
        false => e,
    })?;
    let d = fm.description.trim();
    if d.is_empty() {
        return Err(Error::Invalid(
            "SKILL.md frontmatter has no `description`".into(),
        ));
    }
    if d.chars().count() > MAX_DESCRIPTION {
        return Err(Error::Invalid(format!(
            "`description` is longer than {MAX_DESCRIPTION} characters"
        )));
    }
    let body = text[offset.min(text.len())..]
        .trim_start_matches(['\n', '\r'])
        .to_string();
    Ok((fm, body))
}

/// A skill folder read from disk.
#[derive(Debug, Clone, PartialEq)]
pub struct Skill {
    pub dir: PathBuf,
    pub frontmatter: Frontmatter,
    pub body: String,
    /// Relative paths (with `/`), sorted; symlinks and skipped folders are not listed.
    pub files: Vec<String>,
    pub bytes: u64,
    pub has_scripts: bool,
    pub origin: Option<SkillOrigin>,
    pub warnings: Vec<String>,
}

impl Skill {
    pub fn name(&self) -> &str {
        &self.frontmatter.name
    }

    /// Read and check the skill in `dir`.
    pub fn load(dir: &Path) -> Result<Skill> {
        let md = dir.join(SKILL_FILE);
        let meta = std::fs::metadata(&md).map_err(|e| io(&md, e))?;
        if meta.len() > MAX_SKILL_MD {
            return Err(Error::Invalid(format!(
                "SKILL.md is larger than {} KiB",
                MAX_SKILL_MD / 1024
            )));
        }
        let bytes = std::fs::read(&md).map_err(|e| io(&md, e))?;
        let text = String::from_utf8(bytes)
            .map_err(|_| Error::Invalid("SKILL.md is not UTF-8 text".into()))?;
        let (frontmatter, body) = parse(&text)?;
        let mut files = Vec::new();
        let mut total = 0u64;
        walk(dir, dir, &mut files, &mut total)?;
        files.sort();
        let has_scripts = files.iter().any(|f| is_script(dir, f));
        let mut warnings = Vec::new();
        if let Some(folder) = dir.file_name().and_then(|n| n.to_str())
            && folder != frontmatter.name
        {
            warnings.push(format!(
                "folder `{folder}` differs from the skill name `{}`",
                frontmatter.name
            ));
        }
        let origin = std::fs::read(dir.join(ORIGIN_FILE))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        Ok(Skill {
            dir: dir.to_path_buf(),
            frontmatter,
            body,
            files,
            bytes: total,
            has_scripts,
            origin,
            warnings,
        })
    }

    pub fn info(&self, scope: &str) -> SkillInfo {
        SkillInfo {
            name: self.frontmatter.name.clone(),
            description: self.frontmatter.description.trim().to_string(),
            license: self.frontmatter.license.clone(),
            compatibility: self.frontmatter.compatibility.clone(),
            allowed_tools: self.frontmatter.allowed_tools(),
            files: self.files.len(),
            bytes: self.bytes,
            has_scripts: self.has_scripts,
            scope: scope.to_string(),
            path: self.dir.display().to_string(),
            origin: self.origin.clone(),
            warnings: self.warnings.clone(),
        }
    }

    pub fn detail(&self, scope: &str) -> SkillDetail {
        SkillDetail {
            skill: self.info(scope),
            body: self.body.clone(),
            file_list: self.files.clone(),
            metadata: self.frontmatter.metadata_object(),
        }
    }

    /// A file of the skill as text (at most [`MAX_READ`] bytes); `rel` must stay inside it.
    pub fn read_file(&self, rel: &str) -> Result<String> {
        let rel = check_rel(rel)?;
        if !self.files.iter().any(|f| Path::new(f) == rel) {
            return Err(Error::NotFound(format!(
                "skill `{}` has no file `{}`; files: {}",
                self.name(),
                rel.display(),
                self.files.join(", ")
            )));
        }
        let p = self.dir.join(&rel);
        let meta = std::fs::symlink_metadata(&p).map_err(|e| io(&p, e))?;
        if meta.len() > MAX_READ {
            return Err(Error::Invalid(format!(
                "`{}` is larger than {} KiB",
                rel.display(),
                MAX_READ / 1024
            )));
        }
        let bytes = std::fs::read(&p).map_err(|e| io(&p, e))?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }
}

/// A relative path without `..`, root or prefix parts.
pub(crate) fn check_rel(rel: &str) -> Result<PathBuf> {
    let p = Path::new(rel);
    if rel.is_empty() || p.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(Error::Invalid(format!(
            "`{rel}` must be a relative path inside the skill"
        )));
    }
    Ok(p.to_path_buf())
}

fn is_script(dir: &Path, rel: &str) -> bool {
    if rel.starts_with("scripts/") {
        return true;
    }
    let ext = Path::new(rel)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    if SCRIPT_EXT.contains(&ext) {
        return true;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(m) = std::fs::symlink_metadata(dir.join(rel)) {
            return m.permissions().mode() & 0o111 != 0;
        }
    }
    let _ = dir;
    false
}

/// Files under `dir` (no symlinks, no skipped folders), bounded by [`MAX_FILES`]/[`MAX_BYTES`].
fn walk(root: &Path, dir: &Path, out: &mut Vec<String>, total: &mut u64) -> Result<()> {
    let rd = std::fs::read_dir(dir).map_err(|e| io(dir, e))?;
    for entry in rd {
        let entry = entry.map_err(|e| io(dir, e))?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let ft = entry.file_type().map_err(|e| io(&entry.path(), e))?;
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            if SKIP_DIRS.contains(&name.as_ref()) {
                continue;
            }
            walk(root, &entry.path(), out, total)?;
        } else if ft.is_file() {
            if SKIP_FILES.contains(&name.as_ref()) {
                continue;
            }
            let len = entry.metadata().map_err(|e| io(&entry.path(), e))?.len();
            *total += len;
            let rel = entry
                .path()
                .strip_prefix(root)
                .expect("under root")
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            out.push(rel);
            if out.len() > MAX_FILES {
                return Err(Error::Invalid(format!(
                    "the skill has more than {MAX_FILES} files"
                )));
            }
            if *total > MAX_BYTES {
                return Err(Error::Invalid(format!(
                    "the skill is larger than {} MiB",
                    MAX_BYTES / 1024 / 1024
                )));
            }
        }
    }
    Ok(())
}

/// Folders under `root` (itself included) that hold a `SKILL.md`, up to [`MAX_SCAN_DEPTH`]
/// levels; a skill's own subfolders are not searched. Symlinked folders are followed (users
/// link skills into `~/.claude/skills`), bounded by the depth. A folder reached twice (a link
/// to a skill found elsewhere in the tree, as `.claude/skills/x` → `.agents/skills/x`) is
/// listed once, by its path without links.
pub fn find(root: &Path) -> Vec<PathBuf> {
    find_within(root, None).0
}

/// [`find`], and with `boundary` (a source such as a git clone) links that lead outside it are
/// not followed but reported as problems.
pub fn find_within(root: &Path, boundary: Option<&Path>) -> (Vec<PathBuf>, Vec<SkillProblem>) {
    let boundary = boundary.map(|b| std::fs::canonicalize(b).unwrap_or_else(|_| b.to_path_buf()));
    let mut found: Vec<(PathBuf, bool)> = Vec::new();
    let mut bad = Vec::new();
    find_in(
        root,
        root,
        boundary.as_deref(),
        0,
        false,
        &mut found,
        &mut bad,
    );
    // one entry per real folder; prefer the path reached without links, then the first in order
    found.sort();
    let mut by_real: BTreeMap<PathBuf, (PathBuf, bool)> = BTreeMap::new();
    for (path, via_link) in found {
        let real = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        match by_real.get(&real) {
            Some((_, false)) => {}
            Some((_, true)) if via_link => {}
            _ => {
                by_real.insert(real, (path, via_link));
            }
        }
    }
    let mut out: Vec<PathBuf> = by_real.into_values().map(|(p, _)| p).collect();
    out.sort();
    bad.sort_by(|a: &SkillProblem, b| a.path.cmp(&b.path));
    (out, bad)
}

/// Whether `path` (which may be a link) leads inside `boundary`.
fn inside(path: &Path, boundary: &Path) -> bool {
    std::fs::canonicalize(path).is_ok_and(|real| real.starts_with(boundary))
}

fn find_in(
    root: &Path,
    dir: &Path,
    boundary: Option<&Path>,
    depth: usize,
    via_link: bool,
    out: &mut Vec<(PathBuf, bool)>,
    bad: &mut Vec<SkillProblem>,
) {
    let md = dir.join(SKILL_FILE);
    if md.is_file() {
        if let Some(b) = boundary
            && !inside(&md, b)
        {
            bad.push(SkillProblem {
                path: rel_display(root, dir),
                name: None,
                reason: "SKILL.md is a link to outside the source; not followed".into(),
            });
            return;
        }
        out.push((dir.to_path_buf(), via_link));
        return;
    }
    if depth >= MAX_SCAN_DEPTH {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut dirs: Vec<(PathBuf, bool)> = Vec::new();
    for e in rd.flatten() {
        let n = e.file_name();
        if SKIP_DIRS.contains(&n.to_string_lossy().as_ref()) {
            continue;
        }
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let link = e.file_type().is_ok_and(|t| t.is_symlink());
        if link
            && let Some(b) = boundary
            && !inside(&p, b)
        {
            bad.push(SkillProblem {
                path: rel_display(root, &p),
                name: None,
                reason: "a link to outside the source; not followed".into(),
            });
            continue;
        }
        dirs.push((p, link));
    }
    dirs.sort();
    for (d, link) in dirs {
        find_in(root, &d, boundary, depth + 1, via_link || link, out, bad);
    }
}

/// Skills found under `root`, and folders with a `SKILL.md` that are not valid skills.
pub fn scan(root: &Path) -> (Vec<Skill>, Vec<SkillProblem>) {
    scan_within(root, None)
}

/// [`scan`] with the link rules of [`find_within`].
pub fn scan_within(root: &Path, boundary: Option<&Path>) -> (Vec<Skill>, Vec<SkillProblem>) {
    let mut ok = Vec::new();
    let (dirs, mut bad) = find_within(root, boundary);
    for dir in dirs {
        match Skill::load(&dir) {
            Ok(s) => ok.push(s),
            Err(e) => bad.push(SkillProblem {
                path: rel_display(root, &dir),
                name: None,
                reason: e.to_string(),
            }),
        }
    }
    (ok, bad)
}

pub(crate) fn rel_display(root: &Path, dir: &Path) -> String {
    match dir.strip_prefix(root) {
        Ok(r) if r.as_os_str().is_empty() => ".".into(),
        Ok(r) => r.display().to_string(),
        Err(_) => dir.display().to_string(),
    }
}

/// The installed skills: one folder per skill under `root`.
#[derive(Debug, Clone)]
pub struct Library {
    root: PathBuf,
}

impl Library {
    pub fn new(root: PathBuf) -> Library {
        Library { root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Installed skills sorted by name, and folders that are not valid skills. Only direct
    /// subfolders count; temporary import folders (`.`-prefixed) are skipped.
    pub fn list(&self) -> (Vec<Skill>, Vec<SkillProblem>) {
        let mut ok = Vec::new();
        let mut bad = Vec::new();
        let Ok(rd) = std::fs::read_dir(&self.root) else {
            return (ok, bad);
        };
        let mut dirs: Vec<PathBuf> = rd
            .flatten()
            .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        dirs.sort();
        for d in dirs {
            match Skill::load(&d) {
                Ok(s) => ok.push(s),
                Err(e) => bad.push(SkillProblem {
                    path: d.display().to_string(),
                    name: d.file_name().map(|n| n.to_string_lossy().into_owned()),
                    reason: e.to_string(),
                }),
            }
        }
        ok.sort_by(|a, b| a.name().cmp(b.name()));
        (ok, bad)
    }

    /// The installed skill `name`.
    pub fn get(&self, name: &str) -> Result<Skill> {
        check_name(name)?;
        let dir = self.root.join(name);
        if !dir.join(SKILL_FILE).is_file() {
            return Err(Error::NotFound(format!("no skill `{name}` is installed")));
        }
        Skill::load(&dir)
    }

    /// Delete the installed skill `name` (its folder); returns the folder.
    pub fn remove(&self, name: &str) -> Result<PathBuf> {
        check_name(name)?;
        let dir = self.root.join(name);
        let meta = std::fs::symlink_metadata(&dir)
            .map_err(|_| Error::NotFound(format!("no skill `{name}` is installed")))?;
        if meta.file_type().is_symlink() {
            std::fs::remove_file(&dir).map_err(|e| io(&dir, e))?;
        } else {
            std::fs::remove_dir_all(&dir).map_err(|e| io(&dir, e))?;
        }
        Ok(dir)
    }

    /// Copy `skill` into the library under its name with `origin`. An installed skill with the
    /// same name is replaced only with `force`. The copy is written to a temporary folder first,
    /// so a failure leaves the library unchanged.
    pub fn install(&self, skill: &Skill, origin: &SkillOrigin, force: bool) -> Result<Skill> {
        let name = skill.name().to_string();
        check_name(&name)?;
        let dest = self.root.join(&name);
        let exists = std::fs::symlink_metadata(&dest).is_ok();
        if exists && !force {
            return Err(Error::Conflict(format!(
                "skill `{name}` is already installed; use --force to replace it"
            )));
        }
        std::fs::create_dir_all(&self.root).map_err(|e| io(&self.root, e))?;
        let tmp = self
            .root
            .join(format!(".install-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let res = (|| {
            for rel in &skill.files {
                let from = skill.dir.join(rel);
                let to = tmp.join(rel);
                if let Some(p) = to.parent() {
                    std::fs::create_dir_all(p).map_err(|e| io(p, e))?;
                }
                std::fs::copy(&from, &to).map_err(|e| io(&from, e))?;
            }
            let o = serde_json::to_vec_pretty(origin).expect("origin json");
            std::fs::write(tmp.join(ORIGIN_FILE), o).map_err(|e| io(&tmp, e))?;
            Ok(())
        })();
        if let Err(e) = res {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(e);
        }
        if exists {
            self.remove(&name)?;
        }
        std::fs::rename(&tmp, &dest).map_err(|e| {
            let _ = std::fs::remove_dir_all(&tmp);
            io(&dest, e)
        })?;
        Skill::load(&dest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn write_skill(dir: &Path, name: &str, desc: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join(SKILL_FILE),
            format!("---\nname: {name}\ndescription: {desc}\n---\n\n# {name}\n\nDo things.\n"),
        )
        .unwrap();
    }

    #[test]
    fn parse_frontmatter_and_body() {
        let (fm, body) = parse(
            "---\nname: pdf-tools\ndescription: Work with PDFs.\nlicense: MIT\nallowed-tools: Bash Read\nversion: 1.2\nmetadata:\n  author: me\n---\n# PDF\nbody\n",
        )
        .unwrap();
        assert_eq!(fm.name, "pdf-tools");
        assert_eq!(fm.allowed_tools(), vec!["Bash", "Read"]);
        assert_eq!(fm.license.as_deref(), Some("MIT"));
        let m = fm.metadata_object();
        assert_eq!(m["author"], "me");
        assert_eq!(m["version"], 1.2);
        assert_eq!(body, "# PDF\nbody\n");
    }

    #[test]
    fn parse_rejects_bad_skills() {
        for (text, needle) in [
            ("# no frontmatter", "must start"),
            ("---\nname: a\n", "closing"),
            ("---\ndescription: d\n---\n", "no `name`"),
            (
                "---\nname: Bad Name\ndescription: d\n---\n",
                "invalid skill name",
            ),
            ("---\nname: ok\n---\n", "no `description`"),
            ("---\nname: [\n---\n", "not valid YAML"),
        ] {
            let e = parse(text).unwrap_err().to_string();
            assert!(e.contains(needle), "{text:?}: {e}");
        }
    }

    #[test]
    fn names() {
        for ok in ["a", "pdf", "weekly-review-coach", "x1-2"] {
            check_name(ok).unwrap();
        }
        let long = "a".repeat(65);
        for bad in [
            "",
            "-a",
            "a-",
            "a--b",
            "A",
            "a_b",
            "a b",
            "../x",
            long.as_str(),
        ] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn load_lists_files_without_symlinks_and_flags_scripts() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("tool");
        write_skill(&d, "tool", "A tool.");
        std::fs::create_dir_all(d.join("scripts")).unwrap();
        std::fs::write(d.join("scripts/run.py"), "print(1)").unwrap();
        std::fs::create_dir_all(d.join(".git")).unwrap();
        std::fs::write(d.join(".git/HEAD"), "x").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/etc/hosts", d.join("hosts")).unwrap();
        let s = Skill::load(&d).unwrap();
        assert_eq!(s.files, vec!["SKILL.md", "scripts/run.py"]);
        assert!(s.has_scripts);
        assert!(s.warnings.is_empty());
        assert!(s.read_file("scripts/run.py").unwrap().contains("print"));
        assert!(s.read_file("../tool/SKILL.md").is_err());
        assert!(s.read_file("hosts").is_err());
    }

    #[test]
    fn find_nested_skills_like_hermes_and_agents_folders() {
        let t = tempfile::tempdir().unwrap();
        write_skill(&t.path().join(".agents/skills/a"), "a", "A.");
        write_skill(&t.path().join("productivity/b"), "b", "B.");
        // a skill's own subfolders are not searched
        write_skill(&t.path().join("productivity/b/inner"), "inner", "I.");
        std::fs::create_dir_all(t.path().join("bad")).unwrap();
        std::fs::write(t.path().join("bad/SKILL.md"), "nope").unwrap();
        let (ok, bad) = scan(t.path());
        let names: Vec<_> = ok.iter().map(|s| s.name().to_string()).collect();
        assert_eq!(names, vec!["a", "b"]);
        assert_eq!(bad.len(), 1);
        assert_eq!(bad[0].path, "bad");
    }

    #[test]
    fn install_conflict_force_and_remove() {
        let t = tempfile::tempdir().unwrap();
        let src = t.path().join("src/x");
        write_skill(&src, "x", "First.");
        let lib = Library::new(t.path().join("lib"));
        let origin = SkillOrigin {
            source: "folder".into(),
            kind: "folder".into(),
            commit: None,
            path: None,
            imported_at: "2026-12-02T00:00:00Z".into(),
        };
        let s = Skill::load(&src).unwrap();
        let installed = lib.install(&s, &origin, false).unwrap();
        assert_eq!(installed.origin.as_ref(), Some(&origin));
        assert_eq!(installed.files, vec!["SKILL.md"]);
        let e = lib.install(&s, &origin, false).unwrap_err();
        assert!(matches!(e, Error::Conflict(_)));
        write_skill(&src, "x", "Second.");
        let s = Skill::load(&src).unwrap();
        lib.install(&s, &origin, true).unwrap();
        assert_eq!(lib.get("x").unwrap().frontmatter.description, "Second.");
        let (all, _) = lib.list();
        assert_eq!(all.len(), 1);
        lib.remove("x").unwrap();
        assert!(matches!(lib.get("x"), Err(Error::NotFound(_))));
        assert!(lib.remove("../src").is_err());
    }
}
