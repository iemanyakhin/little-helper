//! Workspace projects of Little Helper (specs: projects, project-templates; concept §5.5).
//!
//! A project is a folder (usually a git repository) with `.lh/project.yaml` (id, name, memory
//! scope, policies, skills), `.lh/memory/` (the deterministic export of the project's
//! non-private facts) and `AGENTS.md`. This crate works on files only; the registry of known
//! projects lives in the daemon's `lh.db`.
//!
//! - [`manifest`] — `.lh/project.yaml`.
//! - [`template`] — the template format, built-in templates (embedded from `templates/`),
//!   rendering, post-create commands.
//! - [`sources`] — where templates come from (built-in, saved, folder, git URL) and `save`.
//! - [`project`] — create, adopt, rename, project memory files, post-create runs.
//! - [`git`] — git status, first commit, clone.

pub mod git;
pub mod manifest;
pub mod project;
pub mod sources;
pub mod template;

/// The project's own folder inside a project.
pub const LH_DIR: &str = ".lh";
/// `.lh/project.yaml`.
pub const MANIFEST_FILE: &str = "project.yaml";
/// `.lh/memory/`.
pub const MEMORY_DIR: &str = "memory";

/// Memory scope of a project: `project:<id>`.
pub fn scope_of(id: &str) -> String {
    format!("project:{id}")
}

/// The project id of a `project:<id>` scope.
pub fn project_of_scope(scope: &str) -> Option<&str> {
    scope.strip_prefix("project:").filter(|s| !s.is_empty())
}

/// Project ids: 1–64 of `[A-Za-z0-9_-]` (UUIDs in practice).
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("{0}")]
    Exists(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Template(String),
    #[error("git: {0}")]
    Git(String),
    #[error("{0}")]
    Io(String),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Error::Invalid(_) | Error::Template(_) => "invalid_request",
            Error::Exists(_) => "conflict",
            Error::NotFound(_) => "not_found",
            Error::Git(_) | Error::Io(_) => "internal",
        }
    }
}

pub fn io(path: &std::path::Path, e: std::io::Error) -> Error {
    Error::Io(format!("{}: {e}", path.display()))
}

pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_round_trip() {
        assert_eq!(scope_of("abc"), "project:abc");
        assert_eq!(project_of_scope("project:abc"), Some("abc"));
        assert_eq!(project_of_scope("user"), None);
        assert_eq!(project_of_scope("project:"), None);
    }

    #[test]
    fn ids_are_checked() {
        assert!(valid_id("0193-abc_D"));
        assert!(!valid_id(""));
        assert!(!valid_id("../x"));
        assert!(!valid_id("a b"));
    }
}
