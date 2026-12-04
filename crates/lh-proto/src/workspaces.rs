//! Workspace projects and project templates (specs: projects, project-templates,
//! workspace-links).
//!
//! A *workspace project* («Проект» in the UI) is a folder with `.lh/project.yaml`; it lives
//! under `/v1/workspaces` because `/v1/projects` already serves task projects (outcomes,
//! «Результаты» in the UI) since `add-tasks-lists`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{MemoryFact, Project, TaskItem, Thread};

/// SSE event name on `/v1/workspaces/events`.
pub const WORKSPACE_EVENT: &str = "workspace";

/// A registered workspace project. `status`: `ok`, `missing` (the folder or its
/// `.lh/project.yaml` is gone) or `mismatch` (`project.yaml` has another id).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    /// Absolute folder path.
    pub path: String,
    /// Template it was created from (`general`, a local name, a path or a git URL).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_opened_at: Option<String>,
    pub status: String,
    /// Memory scope of the project: `project:<id>`.
    pub memory_scope: String,
}

/// `GET /v1/workspaces`: most recently opened first, then newest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct WorkspaceList {
    pub workspaces: Vec<Workspace>,
}

/// `POST /v1/workspaces` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct NewWorkspace {
    pub name: String,
    /// Template source: a built-in or saved name, a folder path or a git URL (default
    /// `general`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    /// Parent folder (default: the `projects.root` setting). The project folder is
    /// `<location>/<folder>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    /// Folder name (default: derived from `name`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    /// Template variable values.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub variables: BTreeMap<String, String>,
    /// Run the template's post-create commands now (the caller showed them and the user
    /// approved). Without it they stay pending.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub approve_post_create: bool,
}

/// Answer of a create: the project, the files written and the post-create state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreatedWorkspace {
    pub workspace: Workspace,
    /// Paths written, relative to the project folder, sorted.
    pub files: Vec<String>,
    /// The first commit was made.
    pub committed: bool,
    /// Post-create commands waiting for approval.
    pub post_create: Vec<String>,
    /// Results of the commands that ran (when approved).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ran: Vec<CommandResult>,
}

/// `POST /v1/workspaces/adopt` body. Without `confirm` nothing is written: the answer is the
/// plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AdoptRequest {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub confirm: bool,
}

/// What adopting a folder does (or did, with `workspace` set).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdoptPlan {
    pub path: String,
    pub name: String,
    /// The folder already has `.lh/project.yaml` (a cloned project): its id is kept.
    pub existing: bool,
    pub git_repo: bool,
    /// Files that will be (were) created, relative to the folder; existing files are never
    /// changed.
    pub writes: Vec<String>,
    /// Project facts in `.lh/memory/facts.jsonl` not yet in memory (imported on confirm).
    pub facts_to_import: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<Workspace>,
}

/// `PATCH /v1/workspaces/{id}` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct WorkspacePatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Git state of a project folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct GitStatus {
    pub repo: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// No uncommitted changes.
    pub clean: bool,
    /// Changed or untracked paths.
    pub changed: u32,
    /// `origin` URL without credentials.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
    /// Subject of the last commit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_commit: Option<String>,
}

/// Policies of `.lh/project.yaml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct WorkspacePolicy {
    /// `normal` or `local-only`.
    pub privacy: String,
    /// `auto` or a model address.
    pub default_model: String,
}

/// A task project (outcome) linked to a workspace project, with its open actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedOutcome {
    pub project: Project,
    pub open_actions: Vec<TaskItem>,
}

/// A goal linked to one of the project's outcomes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedGoal {
    pub id: String,
    pub title: String,
    pub status: String,
}

/// `GET /v1/workspaces/{id}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceDetail {
    pub workspace: Workspace,
    pub policy: WorkspacePolicy,
    pub skills: Vec<String>,
    pub git: GitStatus,
    /// The start of `AGENTS.md` (at most 2 KiB), when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agents_md: Option<String>,
    /// Current facts of the project scope (private ones flagged).
    pub facts: Vec<MemoryFact>,
    pub outcomes: Vec<LinkedOutcome>,
    pub goals: Vec<LinkedGoal>,
    /// Threads linked to the project or to one of its outcomes, newest first.
    pub threads: Vec<Thread>,
    /// Post-create commands still waiting for approval.
    pub post_create: Vec<String>,
}

/// `POST /v1/workspaces/{id}/post-create` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PostCreateRequest {
    /// `true` runs the pending commands, `false` drops them.
    pub approve: bool,
}

/// One post-create command that ran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandResult {
    pub command: String,
    pub ok: bool,
    /// Last 4 KiB of stdout and stderr.
    pub output: String,
}

/// `POST /v1/workspaces/{id}/post-create` answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PostCreateResult {
    pub ran: Vec<CommandResult>,
}

/// `POST /v1/workspaces/{id}/memory/export` answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MemoryExported {
    pub facts: usize,
    /// Private facts left out of `.lh/memory/`.
    pub private_excluded: usize,
    /// The files changed.
    pub changed: bool,
}

/// `{kind, id}` on `/v1/workspaces/events`; kind `created`, `updated`, `removed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceEvent {
    pub kind: String,
    pub id: String,
}

/// A template variable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateVariable {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
}

/// A template as listed and shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TemplateInfo {
    pub name: String,
    /// `builtin`, `local` (saved by the user), `path` or `git`.
    pub source: String,
    pub description: String,
    pub variables: Vec<TemplateVariable>,
    pub skills: Vec<String>,
    pub post_create: Vec<String>,
    /// Where the template suggests creating projects (the app pre-fills it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_location: Option<String>,
    /// Template files (relative paths), for `show`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

/// `GET /v1/templates`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TemplateList {
    pub templates: Vec<TemplateInfo>,
    /// The `projects.root` setting, expanded.
    pub projects_root: String,
}

/// `POST /v1/templates` body: save a project as a local template.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SaveTemplate {
    pub workspace_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// `DELETE /v1/workspaces/{id}[?forget_memory=true]` (change project-rm-memory).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceRemoved {
    pub id: String,
    /// Memory facts of the project erased (0 without `forget_memory`).
    #[serde(default)]
    pub forgotten_facts: usize,
}
