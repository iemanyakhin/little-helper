//! The template format (spec: project-templates, "Template format"): a folder with
//! `template.yaml`, its files under `files:` (default `./files`), an optional seed of project
//! facts and allowlisted post-create commands.
//!
//! ```yaml
//! name: documents
//! description: Документы
//! variables:
//!   - { name: description, prompt: "О чём", default: "" }
//! files: ./files
//! render: ["**/*.md"]          # optional; default: every UTF-8 file
//! skills: [docx, xlsx, pdf]
//! memory_seed: ./seed-facts.md # optional: "- fact" lines
//! policy: { privacy: normal, default_model: auto }
//! suggested_location: "~/Documents/Little Helper"
//! post_create: ["openspec init --tools codex,claude"]
//! ```
//!
//! Text files are rendered with minijinja (strict undefined, bounded fuel); paths may hold
//! `{{ … }}` too. Built-in variables: `project_name`, `project_id`, `created` (local date),
//! `year`, `template`.

use std::collections::BTreeMap;
use std::path::{Component, Path};

use globset::{Glob, GlobSetBuilder};
use lh_proto::workspaces::{TemplateInfo, TemplateVariable};
use serde::{Deserialize, Serialize};

use crate::manifest::Policy;
use crate::{Error, LH_DIR, Result, io};

/// File with the definition.
pub const TEMPLATE_FILE: &str = "template.yaml";

/// Most files in a template.
pub const MAX_FILES: usize = 2000;
/// Largest template (all files), bytes.
pub const MAX_BYTES: u64 = 50 * 1024 * 1024;

/// Programs a post-create command may start (spec: project-templates, "Post-create commands").
pub const ALLOWED_PROGRAMS: &[&str] = &["git", "openspec", "cargo", "npm", "uv", "make"];

/// Variables every template gets.
pub const BUILTIN_VARS: &[&str] = &["project_name", "project_id", "created", "year", "template"];

/// Rendering budget per file (minijinja fuel).
const FUEL: u64 = 200_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VarDef {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
}

fn default_files() -> String {
    "./files".into()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateDef {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub variables: Vec<VarDef>,
    #[serde(default = "default_files")]
    pub files: String,
    /// Globs of files to render; absent: every UTF-8 file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render: Option<Vec<String>>,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_seed: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<Policy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_location: Option<String>,
    #[serde(default)]
    pub post_create: Vec<String>,
}

/// Where a template came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Builtin,
    Local,
    Path,
    Git,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::Builtin => "builtin",
            Source::Local => "local",
            Source::Path => "path",
            Source::Git => "git",
        }
    }
}

/// A loaded template: its definition and files in memory.
#[derive(Debug, Clone)]
pub struct Template {
    pub def: TemplateDef,
    pub source: Source,
    /// What the user named it by (a name, a path, a URL): recorded in `project.yaml`.
    pub origin: String,
    /// Project files, by path relative to the files folder.
    pub files: BTreeMap<String, Vec<u8>>,
    /// Seed facts.
    pub seed: Vec<String>,
}

/// Template names: 1–64 of `[a-z0-9_-]`, starting with a letter or digit.
pub fn valid_name(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 64
        && n.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && n.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// A relative path inside the project that a template may write: no `..`, not absolute,
/// not inside `.lh/` or `.git/`.
pub fn check_rel(p: &str) -> Result<()> {
    let path = Path::new(p);
    if p.is_empty() || path.is_absolute() {
        return Err(Error::Template(format!("bad template path `{p}`")));
    }
    for c in path.components() {
        if !matches!(c, Component::Normal(_)) {
            return Err(Error::Template(format!("bad template path `{p}`")));
        }
    }
    let first = p.split('/').next().unwrap_or_default();
    if first == LH_DIR || first == ".git" {
        return Err(Error::Template(format!(
            "template path `{p}` is inside {first}/ (written by Little Helper only)"
        )));
    }
    Ok(())
}

/// Split a post-create command into argv without a shell: whitespace separates, single and
/// double quotes group; shell operators are refused; the program must be allowlisted.
pub fn parse_command(cmd: &str) -> Result<Vec<String>> {
    if cmd
        .chars()
        .any(|c| matches!(c, ';' | '|' | '&' | '>' | '<' | '$' | '`' | '\n' | '\r'))
    {
        return Err(Error::Template(format!(
            "post-create command `{cmd}` uses shell syntax; one plain command per line"
        )));
    }
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut has = false;
    for c in cmd.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => cur.push(c),
            (None, '\'' | '"') => {
                quote = Some(c);
                has = true;
            }
            (None, c) if c.is_whitespace() => {
                if has || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            (None, c) => cur.push(c),
        }
    }
    if quote.is_some() {
        return Err(Error::Template(format!(
            "post-create command `{cmd}` has an unclosed quote"
        )));
    }
    if has || !cur.is_empty() {
        out.push(cur);
    }
    let Some(prog) = out.first() else {
        return Err(Error::Template("empty post-create command".into()));
    };
    if !ALLOWED_PROGRAMS.contains(&prog.as_str()) {
        return Err(Error::Template(format!(
            "post-create program `{prog}` is not allowed (allowed: {})",
            ALLOWED_PROGRAMS.join(", ")
        )));
    }
    Ok(out)
}

fn seed_lines(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("- "))
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// `./files` → `files`.
fn norm_dir(d: &str) -> String {
    d.trim()
        .trim_start_matches("./")
        .trim_end_matches('/')
        .to_string()
}

impl Template {
    /// Build from every file of the template folder (paths relative to it, `/`-separated).
    pub fn from_files(
        all: BTreeMap<String, Vec<u8>>,
        source: Source,
        origin: &str,
    ) -> Result<Template> {
        let def_text = all
            .get(TEMPLATE_FILE)
            .ok_or_else(|| Error::Template(format!("`{origin}` has no {TEMPLATE_FILE}")))?;
        let def_text = std::str::from_utf8(def_text)
            .map_err(|_| Error::Template(format!("{TEMPLATE_FILE} is not UTF-8")))?;
        let def: TemplateDef = serde_norway::from_str(def_text)
            .map_err(|e| Error::Template(format!("invalid {TEMPLATE_FILE} of `{origin}`: {e}")))?;
        if !valid_name(&def.name) {
            return Err(Error::Template(format!(
                "template name `{}` must be lowercase letters, digits, - or _",
                def.name
            )));
        }
        let mut seen = std::collections::BTreeSet::new();
        for v in &def.variables {
            if v.name.is_empty()
                || !v
                    .name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
            {
                return Err(Error::Template(format!("bad variable name `{}`", v.name)));
            }
            if BUILTIN_VARS.contains(&v.name.as_str()) {
                return Err(Error::Template(format!(
                    "variable `{}` is built in; do not declare it",
                    v.name
                )));
            }
            if !seen.insert(v.name.clone()) {
                return Err(Error::Template(format!(
                    "variable `{}` declared twice",
                    v.name
                )));
            }
        }
        for c in &def.post_create {
            parse_command(c)?;
        }
        if let Some(p) = &def.policy
            && !crate::manifest::PRIVACY.contains(&p.privacy.as_str())
        {
            return Err(Error::Template(format!(
                "bad policy.privacy `{}`",
                p.privacy
            )));
        }
        let dir = norm_dir(&def.files);
        check_rel(&dir).or_else(|e| if dir.is_empty() { Ok(()) } else { Err(e) })?;
        let prefix = if dir.is_empty() {
            String::new()
        } else {
            format!("{dir}/")
        };
        let mut files = BTreeMap::new();
        for (p, bytes) in &all {
            if let Some(rel) = p.strip_prefix(&prefix) {
                if dir.is_empty() && (p == TEMPLATE_FILE) {
                    continue;
                }
                check_rel(rel)?;
                files.insert(rel.to_string(), bytes.clone());
            }
        }
        let seed = match &def.memory_seed {
            Some(s) => {
                let k = norm_dir(s);
                let t = all
                    .get(&k)
                    .ok_or_else(|| Error::Template(format!("memory_seed `{s}` not found")))?;
                seed_lines(&String::from_utf8_lossy(t))
            }
            None => Vec::new(),
        };
        Ok(Template {
            def,
            source,
            origin: origin.to_string(),
            files,
            seed,
        })
    }

    /// Load a template folder from disk (`.git/` skipped; size limits apply).
    pub fn from_dir(dir: &Path, source: Source, origin: &str) -> Result<Template> {
        if !dir.join(TEMPLATE_FILE).is_file() {
            return Err(Error::Template(format!(
                "{} has no {TEMPLATE_FILE}",
                dir.display()
            )));
        }
        let mut all = BTreeMap::new();
        let mut total = 0u64;
        read_tree(dir, dir, &mut all, &mut total)?;
        Template::from_files(all, source, origin)
    }

    /// The variables with values: `given` over defaults, plus the built-ins. Unknown names
    /// and variables without a value are refused.
    pub fn resolve_vars(
        &self,
        given: &BTreeMap<String, String>,
        builtins: &BTreeMap<String, String>,
    ) -> Result<BTreeMap<String, String>> {
        for k in given.keys() {
            if !self.def.variables.iter().any(|v| &v.name == k) {
                return Err(Error::Invalid(format!(
                    "template `{}` has no variable `{k}`",
                    self.def.name
                )));
            }
        }
        let mut out = builtins.clone();
        for v in &self.def.variables {
            match given.get(&v.name).or(v.default.as_ref()) {
                Some(x) => {
                    out.insert(v.name.clone(), x.clone());
                }
                None => {
                    return Err(Error::Invalid(format!(
                        "template `{}` needs variable `{}`{}",
                        self.def.name,
                        v.name,
                        v.prompt
                            .as_ref()
                            .map(|p| format!(" ({p})"))
                            .unwrap_or_default()
                    )));
                }
            }
        }
        Ok(out)
    }

    /// The project files: rendered paths and contents, sorted by path.
    pub fn render(&self, vars: &BTreeMap<String, String>) -> Result<Vec<(String, Vec<u8>)>> {
        let render_set = match &self.def.render {
            Some(globs) => {
                let mut b = GlobSetBuilder::new();
                for g in globs {
                    b.add(
                        Glob::new(g)
                            .map_err(|e| Error::Template(format!("bad render glob `{g}`: {e}")))?,
                    );
                }
                Some(
                    b.build()
                        .map_err(|e| Error::Template(format!("render globs: {e}")))?,
                )
            }
            None => None,
        };
        let mut out = BTreeMap::new();
        for (p, bytes) in &self.files {
            let path = if p.contains("{{") {
                render_str(p, vars)?
            } else {
                p.clone()
            };
            check_rel(&path)?;
            let wanted = render_set.as_ref().is_none_or(|s| s.is_match(p));
            let body = match (wanted, std::str::from_utf8(bytes)) {
                (true, Ok(text)) if text.contains("{{") || text.contains("{%") => {
                    let mut r =
                        render_str(text, vars).map_err(|e| Error::Template(format!("{p}: {e}")))?;
                    if text.ends_with('\n') && !r.ends_with('\n') {
                        r.push('\n');
                    }
                    r.into_bytes()
                }
                _ => bytes.clone(),
            };
            if out.insert(path.clone(), body).is_some() {
                return Err(Error::Template(format!(
                    "two template files render to `{path}`"
                )));
            }
        }
        Ok(out.into_iter().collect())
    }

    /// Post-create commands as argv (validated at load).
    pub fn commands(&self) -> Vec<Vec<String>> {
        self.def
            .post_create
            .iter()
            .filter_map(|c| parse_command(c).ok())
            .collect()
    }

    pub fn info(&self, with_files: bool) -> TemplateInfo {
        TemplateInfo {
            name: self.def.name.clone(),
            source: self.source.as_str().into(),
            description: self.def.description.clone(),
            variables: self
                .def
                .variables
                .iter()
                .map(|v| TemplateVariable {
                    name: v.name.clone(),
                    prompt: v.prompt.clone(),
                    default: v.default.clone(),
                })
                .collect(),
            skills: self.def.skills.clone(),
            post_create: self.def.post_create.clone(),
            suggested_location: self.def.suggested_location.clone(),
            files: if with_files {
                self.files.keys().cloned().collect()
            } else {
                Vec::new()
            },
        }
    }
}

fn render_str(text: &str, vars: &BTreeMap<String, String>) -> Result<String> {
    let mut env = minijinja::Environment::new();
    env.set_undefined_behavior(minijinja::UndefinedBehavior::Strict);
    env.set_fuel(Some(FUEL));
    env.render_str(text, vars)
        .map_err(|e| Error::Template(format!("render: {e}")))
}

fn read_tree(
    root: &Path,
    dir: &Path,
    out: &mut BTreeMap<String, Vec<u8>>,
    total: &mut u64,
) -> Result<()> {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| io(dir, e))?
        .filter_map(|e| e.ok())
        .collect();
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let p = e.path();
        let name = e.file_name();
        let name = name.to_string_lossy();
        if name == ".git" || name == ".DS_Store" {
            continue;
        }
        let ft = e.file_type().map_err(|e| io(&p, e))?;
        if ft.is_symlink() {
            continue; // never follow links out of the template
        }
        if ft.is_dir() {
            read_tree(root, &p, out, total)?;
        } else if ft.is_file() {
            let rel = p
                .strip_prefix(root)
                .expect("under root")
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            let len = e.metadata().map_err(|e| io(&p, e))?.len();
            *total += len;
            if *total > MAX_BYTES || out.len() >= MAX_FILES {
                return Err(Error::Template(format!(
                    "template {} is too large (limits: {MAX_FILES} files, {} MB)",
                    root.display(),
                    MAX_BYTES / 1024 / 1024
                )));
            }
            out.insert(rel, std::fs::read(&p).map_err(|e| io(&p, e))?);
        }
    }
    Ok(())
}

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/builtin.rs"));
}

/// Names of the built-in templates, in display order.
pub const BUILTIN: &[&str] = &["general", "code", "documents", "research"];

/// A built-in template by name.
pub fn builtin(name: &str) -> Option<Template> {
    if !BUILTIN.contains(&name) {
        return None;
    }
    let prefix = format!("{name}/");
    let all: BTreeMap<String, Vec<u8>> = embedded::FILES
        .iter()
        .filter_map(|(p, b)| p.strip_prefix(&prefix).map(|r| (r.to_string(), b.to_vec())))
        .collect();
    Some(Template::from_files(all, Source::Builtin, name).expect("built-in template is valid"))
}

/// Every built-in template.
pub fn builtins() -> Vec<Template> {
    BUILTIN.iter().filter_map(|n| builtin(n)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vars(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn base() -> BTreeMap<String, String> {
        vars(&[
            ("project_name", "Q4"),
            ("project_id", "p1"),
            ("created", "2026-12-02"),
            ("year", "2026"),
            ("template", "t"),
        ])
    }

    #[test]
    fn builtins_load_and_declare_their_parts() {
        let all = builtins();
        assert_eq!(all.len(), 4);
        let code = builtin("code").unwrap();
        assert!(code.files.contains_key("openspec/config.yaml"));
        assert!(code.files.contains_key("AGENTS.md"));
        assert!(code.files.contains_key("CLAUDE.md"));
        assert_eq!(code.def.skills, vec!["openspec"]);
        assert_eq!(code.commands()[0][0], "openspec");
        let docs = builtin("documents").unwrap();
        assert!(docs.files.contains_key("inbox/.gitkeep"));
        assert!(docs.files.contains_key("out/.gitkeep"));
        assert_eq!(
            docs.def.suggested_location.as_deref(),
            Some("~/Documents/Little Helper")
        );
        assert_eq!(docs.seed.len(), 1);
        let r = builtin("research").unwrap();
        for f in ["sources/.gitkeep", "notes/.gitkeep", "report.md"] {
            assert!(r.files.contains_key(f), "{f}");
        }
        assert!(builtin("nope").is_none());
    }

    #[test]
    fn variables_rendering() {
        let mut all = BTreeMap::new();
        all.insert(
            TEMPLATE_FILE.to_string(),
            b"name: t\nvariables:\n  - { name: client, prompt: \"Client\" }\n  - { name: license, default: MIT }\nrender: [\"*.md\", \"{{ project_name }}/*\"]\n".to_vec(),
        );
        all.insert(
            "files/README.md".into(),
            b"# {{ project_name }} for {{ client }} ({{ license }})\n".to_vec(),
        );
        all.insert("files/raw.txt".into(), b"{{ not rendered }}".to_vec());
        all.insert(
            "files/{{ project_name }}/notes.md".into(),
            b"{{ created }}".to_vec(),
        );
        let t = Template::from_files(all, Source::Path, "x").unwrap();
        // missing variable without default
        let e = t.resolve_vars(&BTreeMap::new(), &base()).unwrap_err();
        assert!(e.to_string().contains("client"), "{e}");
        // unknown variable
        assert!(t.resolve_vars(&vars(&[("nope", "1")]), &base()).is_err());
        let v = t
            .resolve_vars(&vars(&[("client", "ACME")]), &base())
            .unwrap();
        let files: BTreeMap<_, _> = t.render(&v).unwrap().into_iter().collect();
        assert_eq!(
            String::from_utf8(files["README.md"].clone()).unwrap(),
            "# Q4 for ACME (MIT)\n"
        );
        assert_eq!(files["raw.txt"], b"{{ not rendered }}");
        assert_eq!(files["Q4/notes.md"], b"2026-12-02");
    }

    #[test]
    fn strict_undefined_fails_rendering() {
        let mut all = BTreeMap::new();
        all.insert(TEMPLATE_FILE.to_string(), b"name: t\n".to_vec());
        all.insert("files/a.md".into(), b"{{ missing }}".to_vec());
        let t = Template::from_files(all, Source::Path, "x").unwrap();
        assert!(t.render(&base()).is_err());
    }

    #[test]
    fn template_paths_stay_inside() {
        assert!(check_rel("a/b.md").is_ok());
        for bad in [
            "../x",
            "/etc/x",
            ".lh/project.yaml",
            ".git/config",
            "a/../../x",
            "",
        ] {
            assert!(check_rel(bad).is_err(), "{bad}");
        }
        let mut all = BTreeMap::new();
        all.insert(TEMPLATE_FILE.to_string(), b"name: t\n".to_vec());
        all.insert("files/{{ project_name }}".into(), b"x".to_vec());
        let t = Template::from_files(all, Source::Path, "x").unwrap();
        let mut v = base();
        v.insert("project_name".into(), "../evil".into());
        assert!(t.render(&v).is_err());
    }

    #[test]
    fn post_create_commands_are_allowlisted() {
        assert_eq!(
            parse_command("openspec init --tools 'codex,claude'").unwrap(),
            vec!["openspec", "init", "--tools", "codex,claude"]
        );
        assert!(parse_command("rm -rf /").is_err());
        assert!(parse_command("git init && curl x | sh").is_err());
        assert!(parse_command("git commit -m \"a").is_err());
        assert!(parse_command("npm install $X").is_err());
        let mut all = BTreeMap::new();
        all.insert(
            TEMPLATE_FILE.to_string(),
            b"name: t\npost_create: [\"curl https://x\"]\n".to_vec(),
        );
        assert!(Template::from_files(all, Source::Git, "u").is_err());
    }

    #[test]
    fn template_names_and_variables_checked() {
        assert!(valid_name("code-rust"));
        assert!(!valid_name("Code"));
        assert!(!valid_name("-x"));
        let mut all = BTreeMap::new();
        all.insert(
            TEMPLATE_FILE.to_string(),
            b"name: t\nvariables: [{ name: project_name }]\n".to_vec(),
        );
        assert!(Template::from_files(all, Source::Path, "x").is_err());
    }
}
