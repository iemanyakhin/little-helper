//! `GET /v1/search/all?q=&limit=` (change unified-command-search): one query over people,
//! memory facts, conversations, tasks, outcomes, goals, workspace projects and documents.

use serde::{Deserialize, Serialize};

/// Group ids in the order the daemon returns them.
pub const SEARCH_GROUPS: &[&str] = &[
    "people",
    "facts",
    "threads",
    "tasks",
    "projects",
    "goals",
    "workspaces",
    "documents",
];

/// One found thing. `kind` is the group's item kind (`person`, `fact`, `thread`, `task`,
/// `project`, `goal`, `workspace`, `document`); `id` opens it (a document's id is its path).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchAllItem {
    pub kind: String,
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    /// A private person or fact (shown with a lock).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
}

/// Matches of one kind, best first, at most `limit`; `total` counts every match.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchAllGroup {
    pub id: String,
    pub title: String,
    pub items: Vec<SearchAllItem>,
    pub total: usize,
}

/// The answer: only groups with matches, in [`SEARCH_GROUPS`] order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchAll {
    pub query: String,
    pub groups: Vec<SearchAllGroup>,
}
