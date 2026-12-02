//! `.lh/project.yaml`: the source of truth of a project's identity (spec: projects, "Project
//! manifest"). The daemon's registry caches it; when they disagree the file wins.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{Error, LH_DIR, MANIFEST_FILE, Result, io, scope_of, valid_id};

/// Current format version.
pub const VERSION: u32 = 1;

/// Longest project name in characters.
pub const MAX_NAME_CHARS: usize = 120;

/// Privacy policies.
pub const PRIVACY: &[&str] = &["normal", "local-only"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryCfg {
    /// `project:<id>`.
    pub scope: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Policy {
    /// `normal` or `local-only` (only local models; enforced by model routing later).
    pub privacy: String,
    /// `auto` or a model address.
    pub default_model: String,
    /// `allow` (default) or `ask`: whether read-only sandboxed commands (`shell_read`) in this
    /// project run without asking (spec: shell-tool, "Project policy").
    #[serde(skip_serializing_if = "is_allow")]
    pub shell_read: String,
    /// `false` keeps network off for `shell_run` in this project even when `tools.shell.network`
    /// is on; it can never turn network on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shell_run_network: Option<bool>,
}

/// Values of `policy.shell_read`.
pub const SHELL_READ: &[&str] = &["allow", "ask"];

fn is_allow(s: &str) -> bool {
    s == "allow"
}

impl Policy {
    /// `shell_read` must ask for approval in this project.
    pub fn shell_read_asks(&self) -> bool {
        self.shell_read == "ask"
    }

    /// Network for `shell_run` given the global setting: the project can only turn it off.
    pub fn shell_run_network(&self, global: bool) -> bool {
        global && self.shell_run_network != Some(false)
    }
}

impl Default for Policy {
    fn default() -> Self {
        Policy {
            privacy: "normal".into(),
            default_model: "auto".into(),
            shell_read: "allow".into(),
            shell_run_network: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32,
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// RFC 3339.
    pub created: String,
    pub memory: MemoryCfg,
    #[serde(default)]
    pub policy: Policy,
    #[serde(default)]
    pub skills: Vec<String>,
}

/// `<dir>/.lh/project.yaml`.
pub fn path(dir: &Path) -> PathBuf {
    dir.join(LH_DIR).join(MANIFEST_FILE)
}

/// A trimmed, non-empty name of at most [`MAX_NAME_CHARS`] characters without control
/// characters.
pub fn check_name(name: &str) -> Result<String> {
    let n = name.trim();
    if n.is_empty() {
        return Err(Error::Invalid("project name must not be empty".into()));
    }
    if n.chars().count() > MAX_NAME_CHARS {
        return Err(Error::Invalid(format!(
            "project name is longer than {MAX_NAME_CHARS} characters"
        )));
    }
    if n.chars().any(char::is_control) {
        return Err(Error::Invalid(
            "project name must not contain control characters".into(),
        ));
    }
    Ok(n.to_string())
}

impl Manifest {
    pub fn new(id: &str, name: &str, template: Option<String>, created: &str) -> Manifest {
        Manifest {
            version: VERSION,
            id: id.into(),
            name: name.into(),
            template,
            created: created.into(),
            memory: MemoryCfg {
                scope: scope_of(id),
            },
            policy: Policy::default(),
            skills: Vec::new(),
        }
    }

    pub fn validate(&self) -> Result<()> {
        if !valid_id(&self.id) {
            return Err(Error::Invalid(format!("invalid project id `{}`", self.id)));
        }
        check_name(&self.name)?;
        if self.memory.scope != scope_of(&self.id) {
            return Err(Error::Invalid(format!(
                "memory scope must be `{}`",
                scope_of(&self.id)
            )));
        }
        if !PRIVACY.contains(&self.policy.privacy.as_str()) {
            return Err(Error::Invalid(format!(
                "policy.privacy must be one of {}",
                PRIVACY.join(", ")
            )));
        }
        if !SHELL_READ.contains(&self.policy.shell_read.as_str()) {
            return Err(Error::Invalid(format!(
                "policy.shell_read must be one of {}",
                SHELL_READ.join(", ")
            )));
        }
        Ok(())
    }

    /// The manifest of the project folder containing `dir` (the nearest `.lh/project.yaml` in
    /// `dir` or a parent, not above `stop`), `None` when there is none.
    pub fn find_up(dir: &Path, stop: &Path) -> Option<Result<Manifest>> {
        let mut d = Some(dir);
        while let Some(cur) = d {
            if !cur.starts_with(stop) {
                return None;
            }
            if path(cur).is_file() {
                return Manifest::read(cur).transpose();
            }
            d = cur.parent();
        }
        None
    }

    pub fn to_yaml(&self) -> String {
        let body = serde_norway::to_string(self).expect("manifest yaml");
        format!(
            "# Little Helper project (https://github.com/iemanyakhin/little-helper).\n# Memory of this project: .lh/memory/ (private facts are never written here).\n{body}"
        )
    }

    pub fn parse(text: &str) -> Result<Manifest> {
        let m: Manifest = serde_norway::from_str(text)
            .map_err(|e| Error::Invalid(format!("invalid .lh/project.yaml: {e}")))?;
        if m.version > VERSION {
            return Err(Error::Invalid(format!(
                ".lh/project.yaml has version {}; this Little Helper reads up to {VERSION}",
                m.version
            )));
        }
        m.validate()?;
        Ok(m)
    }

    /// The manifest of `dir`, `None` when it has none.
    pub fn read(dir: &Path) -> Result<Option<Manifest>> {
        let p = path(dir);
        match std::fs::read_to_string(&p) {
            Ok(t) => Manifest::parse(&t).map(Some),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io(&p, e)),
        }
    }

    /// Write (replace) `.lh/project.yaml`.
    pub fn write(&self, dir: &Path) -> Result<()> {
        self.validate()?;
        let p = path(dir);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| io(parent, e))?;
        }
        std::fs::write(&p, self.to_yaml()).map_err(|e| io(&p, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_round_trip() {
        let mut m = Manifest::new(
            "abc",
            "Аналитика",
            Some("documents".into()),
            "2026-12-02T10:00:00Z",
        );
        m.skills = vec!["pdf".into()];
        let t = tempfile::tempdir().unwrap();
        m.write(t.path()).unwrap();
        let back = Manifest::read(t.path()).unwrap().unwrap();
        assert_eq!(back, m);
        let text = std::fs::read_to_string(path(t.path())).unwrap();
        assert!(text.contains("scope: project:abc"), "{text}");
    }

    #[test]
    fn manifest_validation() {
        let mut m = Manifest::new("abc", "x", None, "t");
        m.memory.scope = "user".into();
        assert!(m.validate().is_err());
        let m = Manifest::new("a/b", "x", None, "t");
        assert!(m.validate().is_err());
        assert!(check_name("  ").is_err());
        assert_eq!(check_name(" Отчёт ").unwrap(), "Отчёт");
        assert!(
            Manifest::parse(
                "version: 9\nid: a\nname: b\ncreated: t\nmemory: {scope: 'project:a'}\n"
            )
            .is_err()
        );
    }

    #[test]
    fn shell_policies() {
        let t = tempfile::tempdir().unwrap();
        let mut m = Manifest::new("abc", "x", None, "t");
        assert!(
            !m.to_yaml().contains("shell_read"),
            "defaults are not written"
        );
        assert!(!m.policy.shell_read_asks());
        assert!(m.policy.shell_run_network(true));
        m.policy.shell_read = "ask".into();
        m.policy.shell_run_network = Some(false);
        m.write(t.path()).unwrap();
        let sub = t.path().join("docs/2026");
        std::fs::create_dir_all(&sub).unwrap();
        let found = Manifest::find_up(&sub, t.path()).unwrap().unwrap();
        assert!(found.policy.shell_read_asks());
        assert!(!found.policy.shell_run_network(true));
        assert!(!found.policy.shell_run_network(false));
        assert!(Manifest::find_up(&sub, &sub).is_none(), "not above stop");
        m.policy.shell_read = "never".into();
        assert!(m.validate().is_err());
        let p = Manifest::parse(
            "version: 1\nid: a\nname: b\ncreated: t\nmemory: {scope: 'project:a'}\npolicy: {shell_run_network: true}\n",
        )
        .unwrap();
        assert!(
            !p.policy.shell_run_network(false),
            "a project never turns network on"
        );
    }

    #[test]
    fn missing_manifest_is_none() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(Manifest::read(t.path()).unwrap(), None);
    }
}
