//! Skills API types (change add-skills-registry): `/v1/skills`.

use serde::{Deserialize, Serialize};

/// Where an installed skill came from (`.lh-origin.json` inside its folder).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillOrigin {
    /// What the user passed to `lh skills add` (a folder, `claude`, a git URL without
    /// credentials).
    pub source: String,
    /// `folder`, `git`, `claude`, `codex` or `hermes`.
    pub kind: String,
    /// Commit of a git source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// Path of the skill inside the source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// RFC 3339 time of the import.
    pub imported_at: String,
}

/// One skill as listed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillInfo {
    pub name: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compatibility: Option<String>,
    /// `allowed-tools` of the frontmatter (informational: Little Helper's approvals still apply).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_tools: Vec<String>,
    /// Files in the folder, `SKILL.md` included.
    pub files: usize,
    pub bytes: u64,
    /// The folder holds scripts (they run only through the shell tool, with its approvals).
    pub has_scripts: bool,
    /// `user` (installed) or `project` (`<project>/.lh/skills/`).
    pub scope: String,
    /// Folder of the skill.
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<SkillOrigin>,
    /// Problems that do not stop the skill from working (name differs from the folder…).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// A folder that could not be read as a skill, or a skill an import skipped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillProblem {
    /// Folder (relative to the source for imports).
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub reason: String,
}

/// A place skills can be imported from, as offered by `GET /v1/skills`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillSource {
    /// What to pass as `source` (`claude`, `codex`, `hermes` or a git URL).
    pub id: String,
    pub label: String,
    /// Folder or URL.
    pub location: String,
    /// The folder exists (always true for git sources).
    pub available: bool,
    /// Skills found in the folder (`None` for git sources).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skills: Option<usize>,
}

/// `GET /v1/skills[?workspace=<id>]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillList {
    pub skills: Vec<SkillInfo>,
    /// Installed folders that are not valid skills.
    #[serde(default)]
    pub problems: Vec<SkillProblem>,
    #[serde(default)]
    pub sources: Vec<SkillSource>,
}

/// `GET /v1/skills/{name}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillDetail {
    pub skill: SkillInfo,
    /// `SKILL.md` without the frontmatter.
    pub body: String,
    /// Relative paths of every file, sorted.
    pub file_list: Vec<String>,
    /// `metadata` of the frontmatter and fields other agents add (`version`, `tags`…).
    #[serde(default)]
    pub metadata: serde_json::Value,
}

/// `POST /v1/skills`: import skills.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportSkills {
    /// A folder (one skill or a tree of skills), `claude`, `codex`, `hermes`, a git URL
    /// (`https://…`, `git@…`, `github:owner/repo`), optionally with `#sub/folder`.
    pub source: String,
    /// Import only these skill names.
    #[serde(default)]
    pub only: Vec<String>,
    /// Replace installed skills with the same name.
    #[serde(default)]
    pub force: bool,
}

/// Answer of `POST /v1/skills`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportReport {
    pub installed: Vec<SkillInfo>,
    pub skipped: Vec<SkillProblem>,
}

/// Answer of `DELETE /v1/skills/{name}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillRemoved {
    pub name: String,
    pub path: String,
}
