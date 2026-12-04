//! Task list wire types (spec: tasks-lists): item and project operations, list views, the
//! "what now" ranking and change events.

use serde::{Deserialize, Serialize};

use crate::tasks::{Project, TaskItem};

/// SSE event name of [`TasksChanged`].
pub const TASKS_CHANGED: &str = "tasks_changed";

/// Lists an item can be moved to (`done` only through complete).
pub const MOVE_LISTS: &[&str] = &["next", "waiting", "someday", "reference", "trashed"];

/// Lists an item can be created in.
pub const CREATE_LISTS: &[&str] = &["next", "waiting", "someday", "reference"];

/// Energy levels, lowest first.
pub const ENERGIES: &[&str] = &["low", "medium", "high"];

/// `POST /v1/tasks` body. `due` and `defer_until`: an ISO date or datetime, or a phrase
/// resolved by code against now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct NewTask {
    pub title: String,
    /// `next` (default), `waiting`, `someday` or `reference`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contexts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    /// A project outcome: found (case-insensitive) among active and someday projects, or
    /// created active.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate_min: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defer_until: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting_on: Option<String>,
}

/// `PATCH /v1/tasks/{id}` body: `None` keeps a field, an empty string (estimate 0, empty
/// contexts) clears it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TaskPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contexts: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate_min: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting_on: Option<String>,
    /// Link to a person entity by id or exact name (change add-people-v0); empty clears.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting_person_id: Option<String>,
    /// Planned start `YYYY-MM-DD` (change add-gantt); empty clears.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planned_start: Option<String>,
}

/// `POST /v1/tasks/{id}/move` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MoveRequest {
    /// One of [`MOVE_LISTS`].
    pub list: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting_on: Option<String>,
}

/// `POST /v1/tasks/{id}/defer` body; `None` or an empty string clears.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DeferRequest {
    #[serde(default)]
    pub until: Option<String>,
}

/// `POST /v1/tasks/{id}/complete` answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Completed {
    pub item: TaskItem,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<Project>,
    /// The item's active project has no next action left: ask for the next step.
    #[serde(default)]
    pub project_stalled: bool,
}

/// `DELETE /v1/tasks/{id}` and `DELETE /v1/projects/{id}` answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Deleted {
    pub id: String,
}

/// `POST /v1/projects` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct NewProject {
    pub outcome: String,
    /// `active` (default) or `someday`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    /// The first next action, created with the project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_action: Option<String>,
    /// Context of the first action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
}

/// `PATCH /v1/projects/{id}` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProjectPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    /// `active`, `someday` or `dropped` (`done` through complete).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

/// `POST /v1/projects/{id}/complete` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProjectCompleteRequest {
    /// Complete the open (`next`, `waiting`) items too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub force: bool,
}

/// A project with its items (`GET /v1/projects/{id}`, project create and complete answers).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectDetail {
    pub project: Project,
    pub items: Vec<TaskItem>,
}

/// One context group of the next-action list; `context: None` holds items without one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextGroup {
    pub context: Option<String>,
    pub items: Vec<TaskItem>,
}

/// `GET /v1/lists/next` answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct NextList {
    pub groups: Vec<NextGroup>,
}

/// A project in `GET /v1/lists/projects`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectRow {
    pub project: Project,
    /// Items with status `next` (deferred ones included).
    pub next_actions: u32,
    pub waiting: u32,
    /// Active and without a next action.
    pub stalled: bool,
}

/// `GET /v1/lists/projects` answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProjectRows {
    pub projects: Vec<ProjectRow>,
}

/// A waiting item; `overdue`: the follow-up date has passed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitingRow {
    pub item: TaskItem,
    pub overdue: bool,
}

/// `GET /v1/lists/waiting` answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct WaitingList {
    pub items: Vec<WaitingRow>,
}

/// `GET /v1/lists/someday` answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SomedayList {
    pub items: Vec<TaskItem>,
    pub projects: Vec<Project>,
}

/// The filters a "what now" answer was computed with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct NowFilters {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contexts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_min: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy: Option<String>,
    pub limit: usize,
}

/// One ranked next action with the reasons for its place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedAction {
    pub item: TaskItem,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<Project>,
    #[serde(default)]
    pub reasons: Vec<String>,
}

/// `GET /v1/now` answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct NowAnswer {
    /// The instant the ranking was computed at (RFC 3339 with the user's offset).
    pub now: String,
    pub filters: NowFilters,
    pub actions: Vec<RankedAction>,
    /// Matching actions before the limit.
    pub total: usize,
    pub stalled_projects: Vec<Project>,
}

/// `tasks_changed` SSE event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TasksChanged {
    /// `created`, `updated` or `deleted`.
    pub change: String,
    /// `item` or `project`.
    pub kind: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<TaskItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<Project>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_requests_are_empty_objects() {
        assert_eq!(
            serde_json::to_value(TaskPatch::default()).unwrap(),
            serde_json::json!({})
        );
        let d: DeferRequest = serde_json::from_str("{}").unwrap();
        assert_eq!(d.until, None);
        let m: MoveRequest =
            serde_json::from_str(r#"{"list":"waiting","waiting_on":"Олег"}"#).unwrap();
        assert_eq!(m.waiting_on.as_deref(), Some("Олег"));
    }
}
