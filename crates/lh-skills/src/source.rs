//! Import sources: a local folder (one skill or a tree of skills, such as `~/.claude/skills`)
//! or a git repository cloned shallowly into a temporary folder.

use std::path::{Path, PathBuf};
use std::process::Command;

use lh_proto::skills::{ImportReport, SkillOrigin, SkillProblem};

use crate::{Error, Library, Result, rel_display, scan_within};

/// Where skills are imported from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// A local folder; `kind` is `folder` or the alias it came from (`claude`, `codex`,
    /// `hermes`).
    Dir { path: PathBuf, kind: String },
    /// A git repository (`https://`, `ssh://`, `git@host:…`) and a folder inside it.
    Git { url: String, subdir: Option<String> },
}

impl Source {
    /// Parse what the user typed. `aliases` maps names such as `claude` to folders; `home`
    /// expands a leading `~/`. `github:owner/repo[/sub]` is
    /// `https://github.com/owner/repo` (+ `sub`); `#sub/folder` after a URL selects a folder;
    /// GitHub `…/tree/<branch>/<sub>` URLs select `<sub>` (of the default branch).
    pub fn parse(s: &str, aliases: &[(&str, PathBuf)], home: &Path) -> Result<Source> {
        let s = s.trim();
        if s.is_empty() {
            return Err(Error::Invalid("`source` must not be empty".into()));
        }
        if let Some((_, p)) = aliases.iter().find(|(a, _)| *a == s) {
            return Ok(Source::Dir {
                path: p.clone(),
                kind: s.to_string(),
            });
        }
        if let Some(rest) = s.strip_prefix("github:") {
            let parts: Vec<&str> = rest.trim_matches('/').split('/').collect();
            if parts.len() < 2 || parts[..2].iter().any(|p| p.is_empty()) {
                return Err(Error::Invalid(
                    "use github:<owner>/<repo>[/<folder>]".into(),
                ));
            }
            let sub = parts[2..].join("/");
            return Ok(Source::Git {
                url: format!("https://github.com/{}/{}", parts[0], parts[1]),
                subdir: (!sub.is_empty()).then_some(sub),
            });
        }
        let gitish = s.starts_with("https://")
            || s.starts_with("ssh://")
            || s.starts_with("git@")
            || s.starts_with("http://")
            || s.starts_with("file://");
        if gitish {
            if s.starts_with("http://") {
                return Err(Error::Invalid(
                    "plain http:// is not allowed for git sources; use https://".into(),
                ));
            }
            let (url, frag) = match s.split_once('#') {
                Some((u, f)) => (u.to_string(), Some(f.trim_matches('/').to_string())),
                None => (s.to_string(), None),
            };
            let (url, tree) = split_github_tree(&url);
            let subdir = frag.or(tree).filter(|f| !f.is_empty());
            if let Some(sd) = &subdir {
                crate::check_rel(sd)?;
            }
            return Ok(Source::Git { url, subdir });
        }
        let path = match s.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None if s == "~" => home.to_path_buf(),
            None => PathBuf::from(s),
        };
        if !path.is_absolute() {
            return Err(Error::Invalid(format!(
                "`{s}` is not an absolute folder, a known source ({}) or a git URL",
                aliases
                    .iter()
                    .map(|(a, _)| *a)
                    .collect::<Vec<_>>()
                    .join(", ")
            )));
        }
        Ok(Source::Dir {
            path,
            kind: "folder".into(),
        })
    }

    /// The source as shown to the user (URLs without credentials).
    pub fn display(&self) -> String {
        match self {
            Source::Dir { path, .. } => path.display().to_string(),
            Source::Git { url, subdir } => match subdir {
                Some(s) => format!("{}#{s}", lh_projects::git::redact(url)),
                None => lh_projects::git::redact(url),
            },
        }
    }
}

/// `https://github.com/o/r/tree/main/a/b` → (`https://github.com/o/r`, `a/b`).
fn split_github_tree(url: &str) -> (String, Option<String>) {
    if let Some(rest) = url.strip_prefix("https://github.com/") {
        let parts: Vec<&str> = rest.trim_end_matches('/').split('/').collect();
        if parts.len() >= 4 && parts[2] == "tree" {
            return (
                format!("https://github.com/{}/{}", parts[0], parts[1]),
                Some(parts[4..].join("/")),
            );
        }
    }
    (url.trim_end_matches('/').to_string(), None)
}

/// Options of [`import`].
#[derive(Debug, Clone, Default)]
pub struct ImportOptions {
    /// Import only these names (all when empty).
    pub only: Vec<String>,
    /// Replace installed skills with the same name.
    pub force: bool,
    /// RFC 3339 time recorded in the origin.
    pub now: String,
}

/// Import the skills of `source` into `lib`. Invalid folders, duplicates within the source,
/// names not in `only` and conflicts (without `force`) are reported as skipped.
pub fn import(lib: &Library, source: &Source, opts: &ImportOptions) -> Result<ImportReport> {
    match source {
        Source::Dir { path, kind } => {
            if !path.is_dir() {
                return Err(Error::NotFound(format!(
                    "folder {} does not exist",
                    path.display()
                )));
            }
            let display = path.display().to_string();
            import_tree(lib, path, path, None, &display, kind, None, opts)
        }
        Source::Git { url, subdir } => {
            std::fs::create_dir_all(lib.root()).map_err(|e| crate::io(lib.root(), e))?;
            let tmp = lib
                .root()
                .join(format!(".clone-{}-{}", std::process::id(), unique()));
            let _ = std::fs::remove_dir_all(&tmp);
            let res = (|| {
                lh_projects::git::clone(url, &tmp).map_err(|e| Error::Git(e.to_string()))?;
                let commit = head(&tmp);
                let root = match subdir {
                    Some(s) => tmp.join(s),
                    None => tmp.clone(),
                };
                if !root.is_dir() {
                    return Err(Error::NotFound(format!(
                        "the repository has no folder `{}`",
                        subdir.as_deref().unwrap_or("")
                    )));
                }
                import_tree(
                    lib,
                    &tmp,
                    &root,
                    Some(&tmp),
                    &source.display(),
                    "git",
                    commit,
                    opts,
                )
            })();
            let _ = std::fs::remove_dir_all(&tmp);
            res
        }
    }
}

fn unique() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn head(dir: &Path) -> Option<String> {
    let out = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(dir)
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[allow(clippy::too_many_arguments)]
fn import_tree(
    lib: &Library,
    base: &Path,
    root: &Path,
    boundary: Option<&Path>,
    display: &str,
    kind: &str,
    commit: Option<String>,
    opts: &ImportOptions,
) -> Result<ImportReport> {
    let (found, mut skipped) = scan_within(root, boundary);
    for p in &mut skipped {
        p.path = rel_display(base, &root.join(&p.path));
    }
    let mut installed = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for s in found {
        let path = rel_display(base, &s.dir);
        let name = s.name().to_string();
        let skip = |reason: String| SkillProblem {
            path: path.clone(),
            name: Some(name.clone()),
            reason,
        };
        if !opts.only.is_empty() && !opts.only.contains(&name) {
            continue;
        }
        if !seen.insert(name.clone()) {
            skipped.push(skip(format!(
                "another skill named `{name}` comes earlier in the source"
            )));
            continue;
        }
        let origin = SkillOrigin {
            source: display.to_string(),
            kind: kind.to_string(),
            commit: commit.clone(),
            path: (path != ".").then(|| path.clone()),
            imported_at: opts.now.clone(),
        };
        match lib.install(&s, &origin, opts.force) {
            Ok(i) => installed.push(i.info("user")),
            Err(e) => skipped.push(skip(e.to_string())),
        }
    }
    for want in &opts.only {
        if !seen.contains(want) {
            skipped.push(SkillProblem {
                path: ".".into(),
                name: Some(want.clone()),
                reason: format!("no skill `{want}` in the source"),
            });
        }
    }
    Ok(ImportReport { installed, skipped })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::write_skill;

    fn aliases(home: &Path) -> Vec<(&'static str, PathBuf)> {
        vec![("claude", home.join(".claude/skills"))]
    }

    #[test]
    fn parse_sources() {
        let home = Path::new("/home/u");
        let a = aliases(home);
        assert_eq!(
            Source::parse("claude", &a, home).unwrap(),
            Source::Dir {
                path: home.join(".claude/skills"),
                kind: "claude".into()
            }
        );
        assert_eq!(
            Source::parse("~/sk", &a, home).unwrap(),
            Source::Dir {
                path: home.join("sk"),
                kind: "folder".into()
            }
        );
        assert_eq!(
            Source::parse(
                "github:iemanyakhin/little-helper-skills/.agents/skills",
                &a,
                home
            )
            .unwrap(),
            Source::Git {
                url: "https://github.com/iemanyakhin/little-helper-skills".into(),
                subdir: Some(".agents/skills".into())
            }
        );
        assert_eq!(
            Source::parse("https://github.com/o/r/tree/main/skills/x", &a, home).unwrap(),
            Source::Git {
                url: "https://github.com/o/r".into(),
                subdir: Some("skills/x".into())
            }
        );
        assert_eq!(
            Source::parse("git@github.com:o/r.git#a", &a, home).unwrap(),
            Source::Git {
                url: "git@github.com:o/r.git".into(),
                subdir: Some("a".into())
            }
        );
        for bad in [
            "",
            "relative/path",
            "http://x/y",
            "github:onlyowner",
            "https://x/y#../z",
        ] {
            assert!(Source::parse(bad, &a, home).is_err(), "{bad}");
        }
        let s = Source::parse("https://user:tok@example.com/r.git", &a, home).unwrap();
        assert!(!s.display().contains("tok"), "{}", s.display());
    }

    #[test]
    fn import_from_a_claude_folder_with_only_and_duplicates() {
        let t = tempfile::tempdir().unwrap();
        let src = t.path().join("claude");
        write_skill(&src.join("one"), "one", "One.");
        write_skill(&src.join("two"), "two", "Two.");
        write_skill(&src.join("z/one"), "one", "Duplicate.");
        let lib = Library::new(t.path().join("lib"));
        let opts = ImportOptions {
            now: "2026-12-02T00:00:00Z".into(),
            ..ImportOptions::default()
        };
        let r = import(
            &lib,
            &Source::Dir {
                path: src.clone(),
                kind: "claude".into(),
            },
            &opts,
        )
        .unwrap();
        let names: Vec<_> = r.installed.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["one", "two"]);
        assert_eq!(r.skipped.len(), 1);
        assert!(r.skipped[0].reason.contains("comes earlier"));
        let one = lib.get("one").unwrap();
        let o = one.origin.unwrap();
        assert_eq!(
            (o.kind.as_str(), o.path.as_deref()),
            ("claude", Some("one"))
        );
        // a second import without force conflicts; `only` filters and reports misses
        let r = import(
            &lib,
            &Source::Dir {
                path: src,
                kind: "claude".into(),
            },
            &ImportOptions {
                only: vec!["two".into(), "nope".into()],
                ..opts
            },
        )
        .unwrap();
        assert!(r.installed.is_empty());
        let reasons: Vec<_> = r.skipped.iter().map(|p| p.reason.clone()).collect();
        assert!(reasons[0].contains("already installed"), "{reasons:?}");
        assert!(reasons[1].contains("no skill `nope`"), "{reasons:?}");
    }

    #[test]
    fn import_from_a_local_git_repository() {
        let t = tempfile::tempdir().unwrap();
        let repo = t.path().join("repo");
        write_skill(&repo.join(".agents/skills/coach"), "coach", "Coach.");
        let git = |args: &[&str]| {
            let ok = Command::new("git")
                .args(args)
                .current_dir(&repo)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@example.com")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@example.com")
                .output()
                .unwrap()
                .status
                .success();
            assert!(ok, "git {args:?}");
        };
        git(&["init", "-q"]);
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "init"]);
        let lib = Library::new(t.path().join("lib"));
        let url = format!("file://{}", repo.display());
        let src = Source::parse(&url, &[], t.path()).unwrap();
        let r = import(
            &lib,
            &src,
            &ImportOptions {
                now: "2026-12-02T00:00:00Z".into(),
                ..ImportOptions::default()
            },
        )
        .unwrap();
        assert_eq!(r.installed.len(), 1, "{r:?}");
        let o = lib.get("coach").unwrap().origin.unwrap();
        assert_eq!(o.kind, "git");
        assert_eq!(o.commit.as_ref().map(String::len), Some(40));
        assert_eq!(o.path.as_deref(), Some(".agents/skills/coach"));
        // the temporary clone is gone
        let left: Vec<_> = std::fs::read_dir(lib.root())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, vec!["coach"]);
    }

    /// skills-registry «Links inside a source are followed once, links out are refused» (#27).
    #[cfg(unix)]
    #[test]
    fn links_inside_a_git_source_are_followed_once_and_links_out_are_refused() {
        use std::os::unix::fs::symlink;
        let t = tempfile::tempdir().unwrap();
        let repo = t.path().join("repo");
        for name in ["coach", "review"] {
            write_skill(&repo.join(".agents/skills").join(name), name, "Skill.");
        }
        std::fs::create_dir_all(repo.join(".claude/skills")).unwrap();
        for name in ["coach", "review"] {
            symlink(
                format!("../../.agents/skills/{name}"),
                repo.join(".claude/skills").join(name),
            )
            .unwrap();
        }
        // a link to a skill outside the repository, and a SKILL.md linked to an outside file
        write_skill(&t.path().join("outside/secret"), "secret", "Outside.");
        symlink(
            t.path().join("outside/secret"),
            repo.join(".claude/skills/secret"),
        )
        .unwrap();
        std::fs::create_dir_all(repo.join("leak")).unwrap();
        symlink(
            t.path().join("outside/secret/SKILL.md"),
            repo.join("leak/SKILL.md"),
        )
        .unwrap();
        let git = |args: &[&str]| {
            let ok = Command::new("git")
                .args(args)
                .current_dir(&repo)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@example.com")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@example.com")
                .output()
                .unwrap()
                .status
                .success();
            assert!(ok, "git {args:?}");
        };
        git(&["init", "-q"]);
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "init"]);
        let lib = Library::new(t.path().join("lib"));
        let src = Source::parse(&format!("file://{}", repo.display()), &[], t.path()).unwrap();
        let r = import(&lib, &src, &ImportOptions::default()).unwrap();
        let names: Vec<_> = r.installed.iter().map(|s| s.name.clone()).collect();
        assert_eq!(names, vec!["coach", "review"], "{r:?}");
        let o = lib.get("coach").unwrap().origin.unwrap();
        assert_eq!(o.path.as_deref(), Some(".agents/skills/coach"));
        let skipped: Vec<_> = r
            .skipped
            .iter()
            .map(|p| (p.path.as_str(), p.reason.contains("outside the source")))
            .collect();
        assert_eq!(
            skipped,
            vec![(".claude/skills/secret", true), ("leak", true)],
            "{r:?}"
        );
        assert!(lib.get("secret").is_err());
    }

    /// skills-registry «Links inside a source are followed once, links out are refused»: a local
    /// folder may link skills from anywhere (`~/.claude/skills`), each is imported once.
    #[cfg(unix)]
    #[test]
    fn a_local_folder_with_links_to_the_same_skill_imports_it_once() {
        use std::os::unix::fs::symlink;
        let t = tempfile::tempdir().unwrap();
        write_skill(&t.path().join("elsewhere/pdf"), "pdf", "PDF.");
        let dir = t.path().join("claude");
        std::fs::create_dir_all(&dir).unwrap();
        symlink(t.path().join("elsewhere/pdf"), dir.join("pdf")).unwrap();
        symlink(t.path().join("elsewhere/pdf"), dir.join("pdf-again")).unwrap();
        let lib = Library::new(t.path().join("lib"));
        let src = Source::Dir {
            path: dir,
            kind: "claude".into(),
        };
        let r = import(&lib, &src, &ImportOptions::default()).unwrap();
        assert_eq!(r.installed.len(), 1, "{r:?}");
        assert!(r.skipped.is_empty(), "{r:?}");
    }
}
