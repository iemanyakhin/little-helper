//! Skills in the daemon (change add-skills-registry; spec: skills-registry): the installed
//! library `<data>/skills/`, project skills `<project>/.lh/skills/`, imports, the catalog the
//! model sees in its system prompt and the `skill_read` tool.
//!
//! Progressive disclosure: the system prompt lists only names and descriptions; the model loads
//! a skill's instructions (and its reference files) with `skill_read` when a task matches.
//! A project skill with the same name as an installed one wins inside that project.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use lh_proto::skills::{
    ImportReport, ImportSkills, SkillDetail, SkillList, SkillRemoved, SkillSource,
};
use lh_skills::{Error, ImportOptions, Library, Skill, Source};

use crate::store::Clock;
use crate::workspaces::Workspaces;

/// The repository with the user's own skills, offered as an import source.
pub const DEFAULT_REPO: &str = "https://github.com/iemanyakhin/little-helper-skills";
/// Folder of project skills inside a project.
pub const PROJECT_DIR: &str = ".lh/skills";
/// Most skills listed in the system prompt.
pub const PROMPT_MAX_SKILLS: usize = 60;
/// Longest description in the system prompt (characters).
pub const PROMPT_MAX_DESCRIPTION: usize = 300;

pub type Result<T> = std::result::Result<T, Error>;

pub struct Skills {
    lib: Library,
    home: PathBuf,
    clock: Clock,
    workspaces: Arc<Workspaces>,
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| Error::Io(format!("task failed: {e}")))?
}

impl Skills {
    pub fn new(root: PathBuf, home: PathBuf, clock: Clock, workspaces: Arc<Workspaces>) -> Skills {
        Skills {
            lib: Library::new(root),
            home,
            clock,
            workspaces,
        }
    }

    pub fn library(&self) -> &Library {
        &self.lib
    }

    fn aliases(&self) -> Vec<(&'static str, PathBuf)> {
        use lh_platform::paths::skill_sources as s;
        vec![
            ("claude", s::claude(&self.home)),
            ("codex", s::codex(&self.home)),
            ("hermes", s::hermes(&self.home)),
        ]
    }

    /// Folder of a workspace project by id or name.
    async fn project_dir(&self, workspace: Option<&str>) -> Result<Option<PathBuf>> {
        match workspace {
            None => Ok(None),
            Some(w) => self
                .workspaces
                .row(w)
                .await
                .map(|r| Some(PathBuf::from(r.path)))
                .map_err(|e| Error::NotFound(e.to_string())),
        }
    }

    /// `GET /v1/skills`.
    pub async fn list(&self, workspace: Option<&str>) -> Result<SkillList> {
        let project = self.project_dir(workspace).await?;
        let aliases = self.aliases();
        let lib = self.lib.clone();
        let (skills, problems) = blocking(move || {
            let (_, problems) = lib.list();
            Ok((Skills::catalog_of(&lib, project.as_deref()), problems))
        })
        .await?;
        let sources = blocking(move || {
            let mut v: Vec<SkillSource> = aliases
                .into_iter()
                .map(|(id, path)| {
                    let available = path.is_dir();
                    SkillSource {
                        id: id.to_string(),
                        label: match id {
                            "claude" => "Claude Code".into(),
                            "codex" => "Codex".into(),
                            _ => "Hermes Agent".into(),
                        },
                        location: path.display().to_string(),
                        available,
                        skills: available.then(|| lh_skills::find(&path).len()),
                    }
                })
                .collect();
            v.push(SkillSource {
                id: DEFAULT_REPO.into(),
                label: "little-helper-skills (git)".into(),
                location: DEFAULT_REPO.into(),
                available: true,
                skills: None,
            });
            Ok(v)
        })
        .await?;
        Ok(SkillList {
            skills,
            problems,
            sources,
        })
    }

    /// Folder of a workspace project (`None` when it is unknown).
    pub async fn project_dir_of(&self, workspace: &str) -> Option<PathBuf> {
        self.workspaces
            .row(workspace)
            .await
            .ok()
            .map(|r| PathBuf::from(r.path))
    }

    /// Installed skills plus the project's own (which win by name), sorted by name.
    pub fn catalog_of(lib: &Library, project: Option<&Path>) -> Vec<lh_proto::skills::SkillInfo> {
        let (user, _) = lib.list();
        let mut out: Vec<lh_proto::skills::SkillInfo> =
            user.iter().map(|s| s.info("user")).collect();
        if let Some(p) = project {
            let (proj, _) = lh_skills::scan(&p.join(PROJECT_DIR));
            for s in proj {
                out.retain(|u| u.name != s.name());
                out.push(s.info("project"));
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// One skill: the project's when it has one with this name, else the installed one.
    pub fn find(&self, name: &str, project: Option<&Path>) -> Result<(Skill, &'static str)> {
        lh_skills::check_name(name)?;
        if let Some(p) = project {
            let (proj, _) = lh_skills::scan(&p.join(PROJECT_DIR));
            if let Some(s) = proj.into_iter().find(|s| s.name() == name) {
                return Ok((s, "project"));
            }
        }
        self.lib.get(name).map(|s| (s, "user"))
    }

    /// `GET /v1/skills/{name}`.
    pub async fn detail(&self, name: &str, workspace: Option<&str>) -> Result<SkillDetail> {
        let project = self.project_dir(workspace).await?;
        let (s, scope) = self.find(name, project.as_deref())?;
        Ok(s.detail(scope))
    }

    /// `POST /v1/skills`: import from a folder, an alias or git.
    pub async fn import(&self, req: ImportSkills) -> Result<ImportReport> {
        let source = Source::parse(&req.source, &self.aliases(), &self.home)?;
        let opts = ImportOptions {
            only: req.only,
            force: req.force,
            now: crate::store::format_ts((self.clock)()),
        };
        let lib = self.lib.clone();
        let shown = source.display();
        let r = blocking(move || lh_skills::import(&lib, &source, &opts)).await?;
        tracing::info!(
            source = %shown,
            installed = r.installed.len(),
            skipped = r.skipped.len(),
            "skills imported"
        );
        Ok(r)
    }

    /// `DELETE /v1/skills/{name}`: only installed skills (project skills are the project's
    /// files).
    pub async fn remove(&self, name: &str) -> Result<SkillRemoved> {
        let lib = self.lib.clone();
        let n = name.to_string();
        let dir = blocking(move || lib.remove(&n)).await?;
        tracing::info!(skill = name, "skill removed");
        Ok(SkillRemoved {
            name: name.to_string(),
            path: dir.display().to_string(),
        })
    }

    /// The «Skills» block of the system prompt, `None` without skills.
    pub async fn prompt_block(&self, project: Option<PathBuf>) -> Option<String> {
        let lib = self.lib.clone();
        let list =
            tokio::task::spawn_blocking(move || Skills::catalog_of(&lib, project.as_deref()))
                .await
                .ok()?;
        prompt_block(&list)
    }
}

/// Names and descriptions, one line each (bounded), and how to load a skill.
pub fn prompt_block(list: &[lh_proto::skills::SkillInfo]) -> Option<String> {
    if list.is_empty() {
        return None;
    }
    let mut s = String::from(
        "Skills (instructions for specific tasks; when a task matches a skill's description, call skill_read with its name before you start, then follow it; load files it mentions with skill_read {name, file}):\n",
    );
    for i in list.iter().take(PROMPT_MAX_SKILLS) {
        let mut d: String = i
            .description
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if d.chars().count() > PROMPT_MAX_DESCRIPTION {
            d = d.chars().take(PROMPT_MAX_DESCRIPTION - 1).collect();
            d.push('…');
        }
        s.push_str(&format!("- {}: {d}\n", i.name));
    }
    if list.len() > PROMPT_MAX_SKILLS {
        s.push_str(&format!(
            "- … and {} more (skill_read with a name loads any of them)\n",
            list.len() - PROMPT_MAX_SKILLS
        ));
    }
    Some(s.trim_end().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(name: &str, d: &str) -> lh_proto::skills::SkillInfo {
        lh_proto::skills::SkillInfo {
            name: name.into(),
            description: d.into(),
            license: None,
            compatibility: None,
            allowed_tools: vec![],
            files: 1,
            bytes: 1,
            has_scripts: false,
            scope: "user".into(),
            path: "/x".into(),
            origin: None,
            warnings: vec![],
        }
    }

    #[test]
    fn prompt_block_is_bounded() {
        assert_eq!(prompt_block(&[]), None);
        let long = "word ".repeat(200);
        let list: Vec<_> = (0..70).map(|i| info(&format!("s{i}"), &long)).collect();
        let b = prompt_block(&list).unwrap();
        assert!(b.contains("skill_read"));
        assert_eq!(b.lines().filter(|l| l.starts_with("- s")).count(), 60);
        assert!(b.contains("and 10 more"));
        assert!(b.lines().all(|l| l.chars().count() < 340), "{b}");
    }
}
