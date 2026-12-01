//! Path policy for file tools and the shell working folder (spec: file-tools "Root folders",
//! "Secret deny-list"; design §1).
//!
//! A path is expanded (`~`), made absolute (relative paths start at the first root), resolved
//! to canonical form following symlinks (for paths that do not exist yet, the nearest existing
//! ancestor is canonicalized), then checked against the roots and the deny-list.

use std::path::{Path, PathBuf};

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};

/// `~` and `~/x` expanded against `home`.
pub fn expand_home(s: &str, home: &Path) -> PathBuf {
    if s == "~" {
        home.to_path_buf()
    } else if let Some(rest) = s.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(s)
    }
}

/// Roots and deny-list at one moment.
#[derive(Debug, Clone)]
pub struct PathPolicy {
    home: PathBuf,
    /// Canonical roots that exist, in configured order.
    roots: Vec<PathBuf>,
    /// Secret directories, as given and canonical.
    deny_dirs: Vec<PathBuf>,
    names: GlobSet,
}

fn secret_names() -> GlobSet {
    let mut b = GlobSetBuilder::new();
    for n in lh_platform::paths::SECRET_FILE_NAMES {
        b.add(
            GlobBuilder::new(n)
                .literal_separator(true)
                .build()
                .expect("valid glob"),
        );
    }
    b.build().expect("valid glob set")
}

impl PathPolicy {
    /// Roots that do not exist are skipped.
    pub fn new(home: &Path, roots: Vec<PathBuf>, deny_dirs: Vec<PathBuf>) -> PathPolicy {
        let mut canon: Vec<PathBuf> = Vec::new();
        for r in roots {
            if let Ok(c) = std::fs::canonicalize(&r)
                && c.is_dir()
                && !canon.contains(&c)
            {
                canon.push(c);
            }
        }
        let mut deny = Vec::new();
        for d in deny_dirs {
            if let Ok(c) = std::fs::canonicalize(&d)
                && c != d
            {
                deny.push(c);
            }
            deny.push(d);
        }
        PathPolicy {
            home: home.to_path_buf(),
            roots: canon,
            deny_dirs: deny,
            names: secret_names(),
        }
    }

    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    fn roots_list(&self) -> String {
        if self.roots.is_empty() {
            "none (no configured root folder exists)".into()
        } else {
            self.roots
                .iter()
                .map(|r| r.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        }
    }

    /// Whether `p` (absolute) is a protected secret: inside a secret directory or named like a
    /// secret file.
    pub fn is_protected(&self, p: &Path) -> bool {
        if self.deny_dirs.iter().any(|d| p.starts_with(d)) {
            return true;
        }
        p.file_name().is_some_and(|n| self.names.is_match(n))
    }

    /// Resolve and check `input`. Errors are messages for the model.
    pub fn resolve(&self, input: &str) -> Result<PathBuf, String> {
        let input = input.trim();
        let Some(first) = self.roots.first() else {
            return Err(format!(
                "no allowed root folder exists; allowed roots: {}. Ask the user to set tools.fs.roots in settings.yaml",
                self.roots_list()
            ));
        };
        let raw = if input.is_empty() {
            first.clone()
        } else {
            let p = expand_home(input, &self.home);
            if p.is_absolute() { p } else { first.join(p) }
        };
        // Refuse protected names before touching the filesystem.
        if self.is_protected(&raw) {
            return Err(format!(
                "protected file: {} (secrets are never accessed by tools)",
                raw.display()
            ));
        }
        let canon = canonical(&raw)?;
        if !self.roots.iter().any(|r| canon.starts_with(r)) {
            return Err(format!(
                "path {} is outside the allowed roots ({}); allowed roots: {}",
                raw.display(),
                canon.display(),
                self.roots_list()
            ));
        }
        if self.is_protected(&canon) {
            return Err(format!(
                "protected file: {} (secrets are never accessed by tools)",
                canon.display()
            ));
        }
        Ok(canon)
    }
}

/// Canonical form of `p`, following symlinks; for a path that does not exist, the nearest
/// existing ancestor is canonicalized and the rest appended (`..` there is refused).
fn canonical(p: &Path) -> Result<PathBuf, String> {
    if let Ok(c) = std::fs::canonicalize(p) {
        return Ok(c);
    }
    let mut rest: Vec<&std::ffi::OsStr> = Vec::new();
    let mut cur = p;
    loop {
        // A dangling symlink is not "missing": refuse rather than write through it.
        if cur.symlink_metadata().is_ok() {
            let base = std::fs::canonicalize(cur)
                .map_err(|e| format!("cannot resolve {}: {e}", cur.display()))?;
            let mut out = base;
            for c in rest.iter().rev() {
                out.push(c);
            }
            return Ok(out);
        }
        // `file_name` is `None` for a trailing `..`: `..` below a missing folder is refused.
        match (cur.file_name(), cur.parent()) {
            (Some(name), Some(parent)) => {
                rest.push(name);
                cur = parent;
            }
            _ => return Err(format!("cannot resolve {}", p.display())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fx {
        _t: tempfile::TempDir,
        home: PathBuf,
        root: PathBuf,
        policy: PathPolicy,
    }

    fn fx() -> Fx {
        let t = tempfile::tempdir().unwrap();
        let home = std::fs::canonicalize(t.path()).unwrap();
        let root = home.join("Projects");
        std::fs::create_dir_all(root.join("app")).unwrap();
        std::fs::create_dir_all(home.join(".ssh")).unwrap();
        let policy = PathPolicy::new(
            &home,
            vec![root.clone(), home.join("Missing")],
            vec![home.join(".ssh")],
        );
        Fx {
            _t: t,
            home,
            root,
            policy,
        }
    }

    #[cfg(unix)]
    #[test]
    fn escape_via_symlink() {
        let f = fx();
        std::os::unix::fs::symlink("/etc", f.root.join("link")).unwrap();
        let e = f
            .policy
            .resolve(f.root.join("link/hosts").to_str().unwrap())
            .unwrap_err();
        assert!(e.contains("outside the allowed roots"), "{e}");
        assert!(e.contains(f.root.to_str().unwrap()), "names the roots: {e}");
    }

    #[test]
    fn relative_path() {
        let f = fx();
        let p = f.policy.resolve("app/notes.md").unwrap();
        assert_eq!(p, f.root.join("app/notes.md"));
    }

    #[test]
    fn dot_dot_and_tilde() {
        let f = fx();
        let e = f.policy.resolve("app/../../outside.txt").unwrap_err();
        assert!(e.contains("outside the allowed roots"), "{e}");
        assert_eq!(
            f.policy.resolve("~/Projects/app").unwrap(),
            f.root.join("app")
        );
        assert_eq!(
            f.policy.roots(),
            std::slice::from_ref(&f.root),
            "missing root skipped"
        );
        let _ = &f.home;
    }

    #[test]
    fn reading_a_key_file_inside_a_root() {
        let f = fx();
        std::fs::write(f.root.join("app/.env"), "SECRET=1").unwrap();
        for p in [
            "app/.env",
            "app/.env.local",
            "app/server.pem",
            "app/id_ed25519.pub",
        ] {
            let e = f.policy.resolve(p).unwrap_err();
            assert!(e.contains("protected file"), "{p}: {e}");
        }
        assert!(f.policy.resolve("app/env.md").is_ok());
    }

    #[test]
    fn secret_dir_is_protected_even_inside_a_root() {
        let f = fx();
        let p = PathPolicy::new(&f.home, vec![f.home.clone()], vec![f.home.join(".ssh")]);
        let e = p.resolve("~/.ssh/config").unwrap_err();
        assert!(e.contains("protected file"), "{e}");
    }
}
