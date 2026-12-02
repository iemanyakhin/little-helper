//! Create, adopt and rename projects; project memory files; post-create runs (spec: projects).

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use lh_memory::Fact;
use lh_proto::workspaces::CommandResult;

use crate::manifest::{self, Manifest};
use crate::template::Template;
use crate::{Error, LH_DIR, MEMORY_DIR, Result, io, scope_of};

/// `.lh/.gitignore`: local-only files of Little Helper (spec: projects, "Private facts stay
/// out of git").
pub const GITIGNORE: &str =
    "# Little Helper: files that never go to git\ncache/\nmemory/private/\n";

/// Paths inside a project that Little Helper writes.
pub const LH_FILES: &[&str] = &[
    ".lh/project.yaml",
    ".lh/.gitignore",
    ".lh/memory/facts.jsonl",
    ".lh/memory/entities.jsonl",
];

/// Longest post-create command run.
pub const POST_CREATE_TIMEOUT: Duration = Duration::from_secs(300);

/// Kept output of one post-create command (bytes).
const OUTPUT_TAIL: usize = 4096;

/// Longest `AGENTS.md` summary handed to the model (bytes).
pub const AGENTS_SUMMARY_BYTES: usize = 1500;

/// A folder name for a project name: `/`, `:` and control characters become `-`, leading
/// dots are dropped, whitespace is collapsed.
pub fn folder_name(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c == '/' || c == ':' || c == '\\' || c.is_control() {
                '-'
            } else {
                c
            }
        })
        .collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s = s.trim_start_matches('.').trim().to_string();
    if s.is_empty() { "project".into() } else { s }
}

/// What creating a project needs.
pub struct CreateSpec<'a> {
    pub template: &'a Template,
    pub id: String,
    pub name: String,
    /// The project folder (must not exist, or be empty).
    pub dir: PathBuf,
    pub variables: BTreeMap<String, String>,
    /// RFC 3339 instant (the manifest) and the local date (the `created` variable).
    pub now: String,
    pub today: String,
    /// Make the repository and its first commit.
    pub git: bool,
    /// Project facts already in memory (the seed): written to `.lh/memory/` before the
    /// first commit, so a new project starts clean.
    pub facts: Vec<Fact>,
}

/// What creating a project did.
#[derive(Debug, Clone, PartialEq)]
pub struct Created {
    pub manifest: Manifest,
    /// Paths written, relative to the folder, sorted.
    pub files: Vec<String>,
    pub committed: bool,
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| io(p, e))?;
    }
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| io(path, e))?;
    f.write_all(bytes).map_err(|e| io(path, e))
}

fn is_empty_dir(dir: &Path) -> Result<bool> {
    Ok(std::fs::read_dir(dir)
        .map_err(|e| io(dir, e))?
        .next()
        .is_none())
}

/// Default `AGENTS.md` when a template has none.
fn default_agents(name: &str, id: &str) -> String {
    format!(
        "# {name} — инструкции для агента\n\n- Факты об этом проекте запоминай в области проекта (`project:{id}`).\n- Не удаляй и не переписывай файлы пользователя без подтверждения.\n"
    )
}

/// Create a project from a template: render the files, write `.lh/`, `AGENTS.md`, then (with
/// `git`) `git init` and the first commit. Post-create commands are not run here. On failure
/// the folder is removed again if this call created it.
pub fn create(spec: CreateSpec<'_>) -> Result<Created> {
    let name = manifest::check_name(&spec.name)?;
    let dir = &spec.dir;
    let existed = dir.exists();
    if existed {
        if !dir.is_dir() {
            return Err(Error::Exists(format!(
                "{} exists and is not a folder",
                dir.display()
            )));
        }
        if !is_empty_dir(dir)? {
            return Err(Error::Exists(format!(
                "{} already exists and is not empty; use `lh project add` to adopt it",
                dir.display()
            )));
        }
    }
    let mut builtins = BTreeMap::new();
    builtins.insert("project_name".to_string(), name.clone());
    builtins.insert("project_id".to_string(), spec.id.clone());
    builtins.insert("created".to_string(), spec.today.clone());
    builtins.insert(
        "year".to_string(),
        spec.today.get(..4).unwrap_or_default().to_string(),
    );
    builtins.insert("template".to_string(), spec.template.def.name.clone());
    let vars = spec.template.resolve_vars(&spec.variables, &builtins)?;
    let rendered = spec.template.render(&vars)?;
    let mut m = Manifest::new(
        &spec.id,
        &name,
        Some(spec.template.origin.clone()),
        &spec.now,
    );
    if let Some(p) = &spec.template.def.policy {
        m.policy = p.clone();
    }
    m.skills = spec.template.def.skills.clone();
    m.validate()?;
    let result = (|| -> Result<Created> {
        std::fs::create_dir_all(dir).map_err(|e| io(dir, e))?;
        let mut files = Vec::new();
        for (p, bytes) in &rendered {
            write_new(&dir.join(p), bytes)?;
            files.push(p.clone());
        }
        if !rendered.iter().any(|(p, _)| p == "AGENTS.md") {
            write_new(
                &dir.join("AGENTS.md"),
                default_agents(&name, &spec.id).as_bytes(),
            )?;
            files.push("AGENTS.md".into());
        }
        m.write(dir)?;
        write_new(&dir.join(LH_DIR).join(".gitignore"), GITIGNORE.as_bytes())?;
        let mem = dir.join(LH_DIR).join(MEMORY_DIR);
        write_new(&mem.join(lh_memory::export::FACTS_FILE), b"")?;
        write_new(&mem.join(lh_memory::export::ENTITIES_FILE), b"")?;
        if !spec.facts.is_empty() {
            write_memory(dir, &spec.id, &spec.facts)?;
        }
        files.extend(LH_FILES.iter().map(|s| s.to_string()));
        files.sort();
        let committed = if spec.git {
            crate::git::init_and_commit(
                dir,
                &format!(
                    "Little Helper: проект «{name}» по шаблону {}",
                    spec.template.def.name
                ),
            )?
        } else {
            false
        };
        Ok(Created {
            manifest: m.clone(),
            files,
            committed,
        })
    })();
    if result.is_err() {
        if existed {
            // the folder was empty before: empty it again
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    let _ = if p.is_dir() {
                        std::fs::remove_dir_all(&p)
                    } else {
                        std::fs::remove_file(&p)
                    };
                }
            }
        } else {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
    result
}

/// What adopting a folder will do (spec: projects, "Adopt an existing folder").
#[derive(Debug, Clone, PartialEq)]
pub struct AdoptPlan {
    pub dir: PathBuf,
    /// The manifest found, or the one that will be written.
    pub manifest: Manifest,
    pub existing: bool,
    pub git_repo: bool,
    /// Files to create (relative); existing files are never touched.
    pub writes: Vec<String>,
}

/// Plan adopting `dir`. A folder with `.lh/project.yaml` keeps its id and name (unless `name`
/// is given, which is then only a registry name until a rename writes it).
pub fn plan_adopt(dir: &Path, name: Option<&str>, new_id: &str, now: &str) -> Result<AdoptPlan> {
    if !dir.is_dir() {
        return Err(Error::NotFound(format!(
            "{} is not a folder",
            dir.display()
        )));
    }
    let lh = dir.join(LH_DIR);
    if lh.exists() && !lh.is_dir() {
        return Err(Error::Invalid(format!(
            "{} exists and is not a folder",
            lh.display()
        )));
    }
    let found = Manifest::read(dir)?;
    let existing = found.is_some();
    let manifest = match found {
        Some(m) => m,
        None => {
            let default = dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "project".into());
            let n = manifest::check_name(name.unwrap_or(&default))?;
            Manifest::new(new_id, &n, None, now)
        }
    };
    let writes = LH_FILES
        .iter()
        .filter(|p| !dir.join(p).exists())
        .map(|s| s.to_string())
        .collect();
    Ok(AdoptPlan {
        dir: dir.to_path_buf(),
        manifest,
        existing,
        git_repo: crate::git::is_repo(dir),
        writes,
    })
}

/// Carry out a plan: create only the planned files, each with `create_new` (an existing file
/// is never overwritten).
pub fn adopt(plan: &AdoptPlan) -> Result<()> {
    for p in &plan.writes {
        let path = plan.dir.join(p);
        let bytes = match p.as_str() {
            ".lh/project.yaml" => plan.manifest.to_yaml().into_bytes(),
            ".lh/.gitignore" => GITIGNORE.as_bytes().to_vec(),
            _ => Vec::new(),
        };
        write_new(&path, &bytes)?;
    }
    Ok(())
}

/// Rename: rewrite the name in `.lh/project.yaml` (the only file touched).
pub fn rename(dir: &Path, name: &str) -> Result<Manifest> {
    let n = manifest::check_name(name)?;
    let mut m = Manifest::read(dir)?
        .ok_or_else(|| Error::NotFound(format!("{} has no .lh/project.yaml", dir.display())))?;
    m.name = n;
    m.write(dir)?;
    Ok(m)
}

/// Write the project's memory export (non-private facts of its scope) to `.lh/memory/`.
/// Returns the export and whether a file changed.
pub fn write_memory(
    dir: &Path,
    id: &str,
    facts: &[Fact],
) -> Result<(lh_memory::export::Export, bool)> {
    let scope = scope_of(id);
    let mine: Vec<Fact> = facts.iter().filter(|f| f.scope == scope).cloned().collect();
    let ex = lh_memory::export::export(&mine, false);
    let mem = dir.join(LH_DIR).join(MEMORY_DIR);
    std::fs::create_dir_all(&mem).map_err(|e| io(&mem, e))?;
    let mut changed = false;
    for (file, text) in [
        (lh_memory::export::FACTS_FILE, &ex.facts),
        (lh_memory::export::ENTITIES_FILE, &ex.entities),
    ] {
        let p = mem.join(file);
        let old = std::fs::read_to_string(&p).ok();
        if old.as_deref() != Some(text.as_str()) {
            let tmp = mem.join(format!(".{file}.tmp"));
            std::fs::write(&tmp, text).map_err(|e| io(&tmp, e))?;
            std::fs::rename(&tmp, &p).map_err(|e| io(&p, e))?;
            changed = true;
        }
    }
    Ok((ex, changed))
}

/// Facts of `.lh/memory/facts.jsonl` that belong to project `id` (others are ignored).
pub fn read_memory(dir: &Path, id: &str) -> Result<Vec<Fact>> {
    let p = dir
        .join(LH_DIR)
        .join(MEMORY_DIR)
        .join(lh_memory::export::FACTS_FILE);
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io(&p, e)),
    };
    let scope = scope_of(id);
    let facts = lh_memory::export::parse_facts(&text)
        .map_err(|e| Error::Invalid(format!("{}: {e}", p.display())))?;
    Ok(facts
        .into_iter()
        .filter(|f| f.scope == scope && !f.private)
        .collect())
}

/// The start of `AGENTS.md`, at most `max` bytes (cut at a line end when possible).
pub fn agents_summary(dir: &Path, max: usize) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("AGENTS.md")).ok()?;
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    if text.len() <= max {
        return Some(text.to_string());
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let cut = &text[..end];
    let cut = cut.rfind('\n').map(|i| &cut[..i]).unwrap_or(cut);
    Some(format!("{cut}\n…"))
}

fn tail(s: &str) -> String {
    if s.len() <= OUTPUT_TAIL {
        return s.to_string();
    }
    let mut start = s.len() - OUTPUT_TAIL;
    while !s.is_char_boundary(start) {
        start += 1;
    }
    format!("…{}", &s[start..])
}

/// Run approved post-create commands in `dir`, in order, stopping at the first failure.
/// Each command is checked against the allowlist again.
pub fn run_post_create(dir: &Path, commands: &[String]) -> Vec<CommandResult> {
    let mut out = Vec::new();
    for cmd in commands {
        let argv = match crate::template::parse_command(cmd) {
            Ok(a) => a,
            Err(e) => {
                out.push(CommandResult {
                    command: cmd.clone(),
                    ok: false,
                    output: e.to_string(),
                });
                break;
            }
        };
        let mut c = Command::new(&argv[0]);
        c.args(&argv[1..])
            .current_dir(dir)
            .env("GIT_TERMINAL_PROMPT", "0")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let r = crate::git::run_with_timeout(c, POST_CREATE_TIMEOUT);
        let ok = r.is_ok();
        let text = match r {
            Ok(s) => s,
            Err(e) => format!("{}: {e}", argv[0]),
        };
        out.push(CommandResult {
            command: cmd.clone(),
            ok,
            output: tail(text.trim()),
        });
        if !ok {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::template::builtin;

    fn spec<'a>(t: &'a Template, dir: &Path, git: bool) -> CreateSpec<'a> {
        CreateSpec {
            template: t,
            id: "p1".into(),
            name: "Аналитика продаж Q4".into(),
            dir: dir.to_path_buf(),
            variables: BTreeMap::new(),
            now: "2026-12-02T10:00:00Z".into(),
            today: "2026-12-02".into(),
            git,
            facts: vec![],
        }
    }

    #[test]
    fn folder_names() {
        assert_eq!(folder_name("Аналитика продаж Q4"), "Аналитика продаж Q4");
        assert_eq!(folder_name("a/b: c"), "a-b- c");
        assert_eq!(folder_name("..hidden"), "hidden");
        assert_eq!(folder_name("  "), "project");
    }

    #[test]
    fn create_from_each_builtin_template() {
        let root = tempfile::tempdir().unwrap();
        for t in crate::template::builtins() {
            let dir = root.path().join(&t.def.name);
            let c = create(spec(&t, &dir, crate::git::available())).unwrap();
            assert!(dir.join("AGENTS.md").is_file(), "{}", t.def.name);
            let m = Manifest::read(&dir).unwrap().unwrap();
            assert_eq!(m.id, "p1");
            assert_eq!(m.memory.scope, "project:p1");
            assert_eq!(m.template.as_deref(), Some(t.def.name.as_str()));
            assert_eq!(m.skills, t.def.skills);
            let agents = std::fs::read_to_string(dir.join("AGENTS.md")).unwrap();
            assert!(agents.contains("Аналитика продаж Q4"), "{agents}");
            assert!(!agents.contains("{{"), "{agents}");
            for f in LH_FILES {
                assert!(c.files.iter().any(|x| x == f), "{f}");
                assert!(dir.join(f).exists(), "{f}");
            }
            if c.committed {
                let s = crate::git::status(&dir);
                assert!(s.clean, "{}: {s:?}", t.def.name);
            }
        }
        assert!(root.path().join("documents/inbox/.gitkeep").is_file());
        assert!(root.path().join("documents/out/.gitkeep").is_file());
        assert!(root.path().join("code/openspec/config.yaml").is_file());
        assert!(root.path().join("research/report.md").is_file());
    }

    #[test]
    fn create_refuses_a_non_empty_folder() {
        let t = builtin("general").unwrap();
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("keep.txt"), "mine").unwrap();
        let e = create(spec(&t, root.path(), false)).unwrap_err();
        assert!(matches!(e, Error::Exists(_)), "{e}");
        assert_eq!(
            std::fs::read_to_string(root.path().join("keep.txt")).unwrap(),
            "mine"
        );
    }

    #[test]
    fn failed_create_leaves_nothing() {
        let mut t = builtin("general").unwrap();
        t.files.insert("bad.md".into(), b"{{ nope }}".to_vec());
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("x");
        assert!(create(spec(&t, &dir, false)).is_err());
        assert!(!dir.exists());
    }

    fn snapshot(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        let mut out = BTreeMap::new();
        fn walk(root: &Path, d: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(root, &p, out);
                } else {
                    out.insert(
                        p.strip_prefix(root).unwrap().to_string_lossy().into_owned(),
                        std::fs::read(&p).unwrap(),
                    );
                }
            }
        }
        walk(dir, dir, &mut out);
        out
    }

    #[test]
    fn adopt_existing_repo_without_modifying_files() {
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("repo");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("AGENTS.md"), "my own rules").unwrap();
        std::fs::write(dir.join("src/main.rs"), "fn main() {}").unwrap();
        if crate::git::available() {
            crate::git::init_and_commit(&dir, "mine").unwrap();
        }
        let before = snapshot(&dir);
        let plan = plan_adopt(&dir, None, "id1", "2026-12-02T10:00:00Z").unwrap();
        assert!(!plan.existing);
        assert_eq!(plan.manifest.name, "repo");
        assert_eq!(
            plan.writes,
            LH_FILES.iter().map(|s| s.to_string()).collect::<Vec<_>>()
        );
        // planning writes nothing
        assert_eq!(snapshot(&dir), before);
        adopt(&plan).unwrap();
        let after = snapshot(&dir);
        for (k, v) in &before {
            assert_eq!(after.get(k), Some(v), "{k} changed");
        }
        let new: Vec<&String> = after.keys().filter(|k| !before.contains_key(*k)).collect();
        assert!(new.iter().all(|k| k.starts_with(".lh/")), "{new:?}");
        // adopting again: the manifest is found, nothing to write
        let again = plan_adopt(&dir, Some("Other"), "id2", "t").unwrap();
        assert!(again.existing);
        assert_eq!(again.manifest.id, "id1");
        assert!(again.writes.is_empty());
    }

    #[test]
    fn adopt_refuses_files() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("file.txt");
        std::fs::write(&f, "x").unwrap();
        assert!(matches!(
            plan_adopt(&f, None, "i", "t"),
            Err(Error::NotFound(_))
        ));
        assert!(plan_adopt(&t.path().join("none"), None, "i", "t").is_err());
    }

    #[test]
    fn rename_touches_only_the_manifest() {
        let t = builtin("general").unwrap();
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("g");
        create(spec(&t, &dir, false)).unwrap();
        let before = snapshot(&dir);
        let m = rename(&dir, "Новое имя").unwrap();
        assert_eq!(m.name, "Новое имя");
        let after = snapshot(&dir);
        for (k, v) in &before {
            if k != ".lh/project.yaml" {
                assert_eq!(after.get(k), Some(v), "{k}");
            }
        }
    }

    fn fact(id: &str, scope: &str, private: bool) -> Fact {
        lh_memory::Fact {
            id: id.into(),
            text: format!("fact {id}"),
            kind: lh_memory::Kind::Fact,
            entities: vec![],
            scope: scope.into(),
            valid_from: "2026-12-02T10:00:00.000000Z".into(),
            valid_to: None,
            recorded_at: "2026-12-02T10:00:00.000000Z".into(),
            source: lh_memory::Source::Manual,
            confidence: 1.0,
            private,
            pinned: false,
            supersedes: None,
            superseded_by: None,
        }
    }

    #[test]
    fn project_memory_round_trip_without_private_facts() {
        let t = tempfile::tempdir().unwrap();
        let facts = vec![
            fact("a", "project:p1", false),
            fact("b", "project:p1", true),
            fact("c", "user", false),
            fact("d", "project:p2", false),
        ];
        let (ex, changed) = write_memory(t.path(), "p1", &facts).unwrap();
        assert!(changed);
        assert_eq!(ex.fact_count, 1);
        assert_eq!(ex.private_excluded, 1);
        let text = std::fs::read_to_string(t.path().join(".lh/memory/facts.jsonl")).unwrap();
        assert!(text.contains("fact a") && !text.contains("fact b") && !text.contains("fact c"));
        // deterministic: same input, no change
        let (_, changed) = write_memory(t.path(), "p1", &facts).unwrap();
        assert!(!changed);
        let back = read_memory(t.path(), "p1").unwrap();
        assert_eq!(back, vec![fact("a", "project:p1", false)]);
        assert!(read_memory(t.path(), "p2").unwrap().is_empty());
    }

    #[test]
    fn agents_summary_is_bounded() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(agents_summary(t.path(), 100), None);
        let long = "строка правил\n".repeat(200);
        std::fs::write(t.path().join("AGENTS.md"), &long).unwrap();
        let s = agents_summary(t.path(), AGENTS_SUMMARY_BYTES).unwrap();
        assert!(s.len() <= AGENTS_SUMMARY_BYTES + 4, "{}", s.len());
        assert!(s.ends_with('…'));
    }

    #[test]
    fn post_create_runs_only_allowlisted_commands() {
        let t = tempfile::tempdir().unwrap();
        let r = run_post_create(t.path(), &["rm -rf x".into(), "git --version".into()]);
        assert_eq!(r.len(), 1);
        assert!(!r[0].ok);
        if crate::git::available() {
            let r = run_post_create(t.path(), &["git --version".into()]);
            assert!(r[0].ok, "{r:?}");
            assert!(r[0].output.contains("git version"));
        }
    }
}
