//! Where templates come from (spec: project-templates, "Template sources"): built-in names,
//! templates the user saved (`<data>/templates/<name>/`), a folder path, or a git URL (cloned
//! into `<cache>/templates/`; nothing in it runs without approval). `save` turns a project
//! into a saved template.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::manifest::Manifest;
use crate::template::{self, Source, TEMPLATE_FILE, Template, TemplateDef, VarDef};
use crate::{Error, LH_DIR, Result, io};

/// Template folders of the user and the clone cache.
#[derive(Debug, Clone)]
pub struct Sources {
    /// Saved templates: `<data>/templates`.
    pub user_dir: PathBuf,
    /// Git clones: `<cache>/templates`.
    pub cache_dir: PathBuf,
    /// The home directory (for `~/…` paths).
    pub home: PathBuf,
}

/// Whether `spec` names a git repository.
pub fn is_git_url(spec: &str) -> bool {
    let s = spec.trim();
    s.starts_with("https://")
        || s.starts_with("http://")
        || s.starts_with("ssh://")
        || s.starts_with("git://")
        || s.starts_with("file://")
        || (s.starts_with("git@") && s.contains(':'))
}

/// Whether `spec` is a folder path.
pub fn is_path(spec: &str) -> bool {
    let s = spec.trim();
    s.starts_with('/') || s.starts_with("~/") || s.starts_with("./") || s.starts_with("../")
}

/// Expand a leading `~/`.
pub fn expand(p: &str, home: &Path) -> PathBuf {
    match p.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None if p == "~" => home.to_path_buf(),
        None => PathBuf::from(p),
    }
}

/// A stable short hash (FNV-1a) for cache folder names.
fn fnv(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

impl Sources {
    /// A template by name, path or URL.
    pub fn resolve(&self, spec: &str) -> Result<Template> {
        let spec = spec.trim();
        if spec.is_empty() {
            return Err(Error::Invalid("template must not be empty".into()));
        }
        if is_git_url(spec) {
            let dest = self.cache_dir.join(fnv(spec));
            if dest.exists() {
                std::fs::remove_dir_all(&dest).map_err(|e| io(&dest, e))?;
            }
            crate::git::clone(spec, &dest)?;
            return Template::from_dir(&dest, Source::Git, spec);
        }
        if is_path(spec) {
            let dir = expand(spec, &self.home);
            return Template::from_dir(&dir, Source::Path, spec);
        }
        if let Some(t) = template::builtin(spec) {
            return Ok(t);
        }
        if template::valid_name(spec) {
            let dir = self.user_dir.join(spec);
            if dir.join(TEMPLATE_FILE).is_file() {
                return Template::from_dir(&dir, Source::Local, spec);
            }
        }
        Err(Error::NotFound(format!(
            "no template `{spec}` (built-in: {}; or a saved name, a folder path, a git URL)",
            template::BUILTIN.join(", ")
        )))
    }

    /// Built-in templates, then saved ones by name (broken saved ones are skipped).
    pub fn list(&self) -> Vec<Template> {
        let mut out = template::builtins();
        let mut names: Vec<String> = std::fs::read_dir(&self.user_dir)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.path().join(TEMPLATE_FILE).is_file())
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        for n in names {
            if template::BUILTIN.contains(&n.as_str()) {
                continue;
            }
            match Template::from_dir(&self.user_dir.join(&n), Source::Local, &n) {
                Ok(t) => out.push(t),
                Err(e) => tracing::warn!(template = %n, "saved template skipped: {e}"),
            }
        }
        out
    }

    /// Save the project in `dir` as template `name` (spec: project-templates, "Save a project
    /// as a template"): its files (tracked ones in a repository) without `.lh/` and `.git/`,
    /// the project name and id replaced by `{{ project_name }}` and `{{ project_id }}` in `AGENTS.md` and `README.md` when
    /// they have no template syntax of their own (only those two are rendered), skills and
    /// policy from `.lh/project.yaml`.
    pub fn save(&self, dir: &Path, name: &str, description: Option<&str>) -> Result<Template> {
        if !template::valid_name(name) {
            return Err(Error::Invalid(format!(
                "template name `{name}` must be lowercase letters, digits, - or _"
            )));
        }
        if template::BUILTIN.contains(&name) {
            return Err(Error::Exists(format!("`{name}` is a built-in template")));
        }
        let dest = self.user_dir.join(name);
        if dest.exists() {
            return Err(Error::Exists(format!("template `{name}` already exists")));
        }
        let m = Manifest::read(dir)?
            .ok_or_else(|| Error::NotFound(format!("{} is not a project", dir.display())))?;
        let files = match crate::git::tracked(dir) {
            Some(v) => v,
            None => {
                let t = Template::from_dir_any(dir)?;
                t.into_keys().collect()
            }
        };
        let mut picked: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut total = 0u64;
        for f in files {
            let first = f.split('/').next().unwrap_or_default();
            if first == LH_DIR || first == ".git" || f.ends_with(".DS_Store") {
                continue;
            }
            let p = dir.join(&f);
            if !p.is_file() || p.is_symlink() {
                continue;
            }
            let bytes = std::fs::read(&p).map_err(|e| io(&p, e))?;
            total += bytes.len() as u64;
            if total > template::MAX_BYTES || picked.len() >= template::MAX_FILES {
                return Err(Error::Invalid(format!(
                    "the project is too large for a template ({} files, {} MB at most)",
                    template::MAX_FILES,
                    template::MAX_BYTES / 1024 / 1024
                )));
            }
            picked.insert(f, bytes);
        }
        let mut render = Vec::new();
        for f in ["AGENTS.md", "README.md"] {
            if let Some(b) = picked.get_mut(f)
                && let Ok(text) = std::str::from_utf8(b)
                && !text.contains("{{")
                && !text.contains("{%")
                && !text.contains("{#")
            {
                *b = text
                    .replace(&m.name, "{{ project_name }}")
                    .replace(&m.id, "{{ project_id }}")
                    .into_bytes();
                render.push(f.to_string());
            }
        }
        let def = TemplateDef {
            name: name.to_string(),
            description: description
                .map(str::to_string)
                .unwrap_or_else(|| format!("Сохранено из проекта «{}»", m.name)),
            variables: Vec::<VarDef>::new(),
            files: "./files".into(),
            render: Some(render),
            skills: m.skills.clone(),
            memory_seed: None,
            policy: Some(m.policy.clone()),
            suggested_location: None,
            post_create: Vec::new(),
        };
        let tmp = self.user_dir.join(format!(".{name}.tmp"));
        if tmp.exists() {
            std::fs::remove_dir_all(&tmp).map_err(|e| io(&tmp, e))?;
        }
        let write = || -> Result<()> {
            for (f, bytes) in &picked {
                let p = tmp.join("files").join(f);
                if let Some(parent) = p.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| io(parent, e))?;
                }
                std::fs::write(&p, bytes).map_err(|e| io(&p, e))?;
            }
            std::fs::create_dir_all(&tmp).map_err(|e| io(&tmp, e))?;
            let yaml = serde_norway::to_string(&def).expect("template yaml");
            let p = tmp.join(TEMPLATE_FILE);
            std::fs::write(&p, yaml).map_err(|e| io(&p, e))?;
            std::fs::rename(&tmp, &dest).map_err(|e| io(&dest, e))
        };
        if let Err(e) = write() {
            let _ = std::fs::remove_dir_all(&tmp);
            return Err(e);
        }
        Template::from_dir(&dest, Source::Local, name)
    }
}

impl Template {
    /// Every file of a folder (no template.yaml needed), for saving untracked projects.
    fn from_dir_any(dir: &Path) -> Result<BTreeMap<String, ()>> {
        let mut out = BTreeMap::new();
        fn walk(root: &Path, d: &Path, out: &mut BTreeMap<String, ()>) -> Result<()> {
            let mut v: Vec<_> = std::fs::read_dir(d)
                .map_err(|e| io(d, e))?
                .flatten()
                .collect();
            v.sort_by_key(|e| e.file_name());
            for e in v {
                let p = e.path();
                let n = e.file_name().to_string_lossy().into_owned();
                if n == ".git" || n == LH_DIR {
                    continue;
                }
                let ft = e.file_type().map_err(|e| io(&p, e))?;
                if ft.is_dir() {
                    walk(root, &p, out)?;
                } else if ft.is_file() {
                    let rel = p
                        .strip_prefix(root)
                        .expect("under root")
                        .components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/");
                    out.insert(rel, ());
                    if out.len() > template::MAX_FILES {
                        return Err(Error::Invalid("the project has too many files".into()));
                    }
                }
            }
            Ok(())
        }
        walk(dir, dir, &mut out)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::{CreateSpec, create};

    fn sources(t: &Path) -> Sources {
        Sources {
            user_dir: t.join("data/templates"),
            cache_dir: t.join("cache/templates"),
            home: t.join("home"),
        }
    }

    #[test]
    fn spec_kinds() {
        assert!(is_git_url("https://github.com/a/b.git"));
        assert!(is_git_url("git@github.com:a/b.git"));
        assert!(!is_git_url("general"));
        assert!(is_path("~/t"));
        assert!(is_path("/tmp/t"));
        assert!(!is_path("general"));
    }

    #[test]
    fn resolve_builtin_local_path_and_unknown() {
        let t = tempfile::tempdir().unwrap();
        let s = sources(t.path());
        assert_eq!(s.resolve("documents").unwrap().source, Source::Builtin);
        assert!(matches!(s.resolve("nope"), Err(Error::NotFound(_))));
        let dir = t.path().join("home/tpl");
        std::fs::create_dir_all(dir.join("files")).unwrap();
        std::fs::write(dir.join(TEMPLATE_FILE), "name: mine\n").unwrap();
        std::fs::write(dir.join("files/a.md"), "# {{ project_name }}").unwrap();
        let tpl = s.resolve("~/tpl").unwrap();
        assert_eq!(tpl.source, Source::Path);
        assert_eq!(tpl.origin, "~/tpl");
        assert!(tpl.files.contains_key("a.md"));
    }

    #[test]
    fn git_template_is_cloned_and_loaded() {
        if !crate::git::available() {
            return;
        }
        let t = tempfile::tempdir().unwrap();
        let repo = t.path().join("tpl-repo");
        std::fs::create_dir_all(repo.join("files")).unwrap();
        std::fs::write(
            repo.join(TEMPLATE_FILE),
            "name: from-git\npost_create: [\"git status\"]\n",
        )
        .unwrap();
        std::fs::write(repo.join("files/README.md"), "# {{ project_name }}\n").unwrap();
        crate::git::init_and_commit(&repo, "tpl").unwrap();
        let s = sources(t.path());
        let url = format!("file://{}", repo.display());
        let tpl = s.resolve(&url).unwrap();
        assert_eq!(tpl.source, Source::Git);
        assert_eq!(tpl.def.post_create, vec!["git status"]);
        // resolving again re-clones into the same cache folder
        s.resolve(&url).unwrap();
        assert_eq!(std::fs::read_dir(&s.cache_dir).unwrap().count(), 1);
    }

    #[test]
    fn save_a_project_as_a_template() {
        let t = tempfile::tempdir().unwrap();
        let s = sources(t.path());
        let tpl = template::builtin("documents").unwrap();
        let dir = t.path().join("p");
        create(CreateSpec {
            template: &tpl,
            id: "p1".into(),
            name: "Отчёт Q4".into(),
            dir: dir.clone(),
            variables: BTreeMap::new(),
            now: "2026-12-02T10:00:00Z".into(),
            today: "2026-12-02".into(),
            git: crate::git::available(),
            facts: vec![],
        })
        .unwrap();
        let saved = s.save(&dir, "my-docs", None).unwrap();
        assert_eq!(saved.source, Source::Local);
        assert!(saved.files.contains_key("inbox/.gitkeep"));
        assert!(!saved.files.keys().any(|k| k.starts_with(".lh")));
        let agents = String::from_utf8(saved.files["AGENTS.md"].clone()).unwrap();
        assert!(agents.contains("{{ project_name }}"), "{agents}");
        assert_eq!(saved.def.skills, vec!["docx", "xlsx", "pdf"]);
        assert!(s.list().iter().any(|t| t.def.name == "my-docs"));
        assert!(matches!(
            s.save(&dir, "my-docs", None),
            Err(Error::Exists(_))
        ));
        assert!(matches!(
            s.save(&dir, "general", None),
            Err(Error::Exists(_))
        ));
        // a project made from the saved template gets its own name
        let dir2 = t.path().join("p2");
        create(CreateSpec {
            template: &saved,
            id: "p2".into(),
            name: "Отчёт Q1".into(),
            dir: dir2.clone(),
            variables: BTreeMap::new(),
            now: "2026-12-02T10:00:00Z".into(),
            today: "2026-12-02".into(),
            git: false,
            facts: vec![],
        })
        .unwrap();
        let a2 = std::fs::read_to_string(dir2.join("AGENTS.md")).unwrap();
        assert!(a2.contains("Отчёт Q1") && !a2.contains("Отчёт Q4"), "{a2}");
    }
}
