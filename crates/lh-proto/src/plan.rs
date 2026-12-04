//! The plan of a project or a goal (change add-gantt, spec: plan-gantt) and the flows of a
//! period (change add-reflection-sankey, spec: reflection-flows). Every date, length, lag,
//! load and flow is computed by the daemon; clients only draw them.

use serde::{Deserialize, Serialize};

use crate::TaskItem;

/// SSE-free: clients reload the plan after a change (the answers carry the new state).
pub const PLAN_SCOPES: &[&str] = &["workspace", "goal", "project"];

/// One bar on the plan; `end` is inclusive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanBar {
    pub id: String,
    /// `task` or `goal` (the span of a goal on its own plan).
    pub kind: String,
    pub title: String,
    /// Row group: the outcome (task project) or «Цель».
    pub section: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    /// `YYYY-MM-DD`.
    pub start: String,
    /// `YYYY-MM-DD`, inclusive.
    pub end: String,
    /// Where the start comes from: `planned`, `defer`, `today`, `done`, `goal`.
    pub start_from: String,
    /// `done`, `active`, `waiting`, `overdue`, `planned`.
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate_min: Option<u32>,
    /// Due date `YYYY-MM-DD` when the item has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    /// Days the bar ends after its due date (or an open item is past it); 0 on time.
    #[serde(default)]
    pub lag_days: i64,
    /// Confirmed dependencies (ids of items that must be done first).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked_by: Vec<String>,
    /// An open dependency is not done yet.
    #[serde(default)]
    pub blocked: bool,
    /// Codes: `blocked` (waits for an open item), `starts_before_blocker` (planned to start
    /// before a dependency ends), `late` (ends after the due date).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// On the critical chain (only computed when the plan has dependencies).
    #[serde(default)]
    pub critical: bool,
    /// Bars of done items, goals and items without dates in the module stay fixed.
    pub editable: bool,
}

/// A dated point on the plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanMilestone {
    pub id: String,
    /// `milestone` (project milestone), `key_result`, `goal_target`, `meeting`.
    pub kind: String,
    pub title: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    pub done: bool,
    /// Dragging changes the date (project milestones and key results).
    pub editable: bool,
    /// The project (milestones) or goal (key results, targets) it belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_id: Option<String>,
    /// Start time `HH:MM` of a meeting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
}

/// A dependency arrow: `from` must be done before `to`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanLink {
    pub from: String,
    pub to: String,
    /// `confirmed` (solid) or `proposed` (suggested by the model: dashed until confirmed).
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// Planned load of one week against the weekly capacity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeekLoad {
    /// First day `YYYY-MM-DD` (the user's week start).
    pub start: String,
    /// Last day, inclusive.
    pub end: String,
    /// Estimated hours of every open item planned this week (all projects).
    pub hours: f64,
    /// The part of `hours` from this plan.
    pub plan_hours: f64,
    /// Hours of busy meetings that week (shown, not counted against the capacity).
    pub meeting_hours: f64,
    pub capacity_h: f64,
    pub over: bool,
}

/// `GET /v1/plan?workspace=|goal=|project=`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanView {
    /// `workspace`, `goal` or `project`.
    pub scope: String,
    pub id: String,
    pub title: String,
    /// `YYYY-MM-DD` in the user's zone.
    pub today: String,
    /// The span every bar and milestone fits in (`YYYY-MM-DD`, inclusive).
    pub from: String,
    pub to: String,
    pub bars: Vec<PlanBar>,
    pub milestones: Vec<PlanMilestone>,
    pub links: Vec<PlanLink>,
    pub weeks: Vec<WeekLoad>,
    pub capacity_h: f64,
    /// Ids of the critical chain, first to last (empty without dependencies).
    #[serde(default)]
    pub critical: Vec<String>,
    /// Task projects on this plan, for adding milestones.
    #[serde(default)]
    pub projects: Vec<PlanProject>,
    /// The calendar could not be read: meetings may be missing.
    #[serde(default)]
    pub calendar_stale: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanProject {
    pub id: String,
    pub outcome: String,
}

/// `PATCH /v1/plan/tasks/{id}`: new dates from a drag, a keyboard move or the table. A move
/// sends both, a resize only `due`. Empty `planned_start` clears it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanTaskChange {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planned_start: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
}

/// What a plan change did: the new item and the «Отменить» entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlanChanged {
    /// One line, «Перенёс „…“ на 8 дек».
    pub summary: String,
    /// `POST /v1/undo/{id}` takes it back (60 minutes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task: Option<TaskItem>,
    /// Warnings of the changed item after the change (`blocked`, `starts_before_blocker`…).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// `POST /v1/plan/links` and `POST /v1/plan/links/remove` body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkRequest {
    /// The item that waits.
    pub task_id: String,
    /// The item that must be done first.
    pub blocked_by: String,
}

/// `POST /v1/plan/links/proposals` body (the model's suggestion; the tool uses it too).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkProposal {
    pub task_id: String,
    pub blocked_by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// A project milestone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Milestone {
    pub id: String,
    pub project_id: String,
    pub title: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

/// `POST /v1/plan/milestones`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewMilestone {
    pub project_id: String,
    pub title: String,
    pub date: String,
}

/// `PATCH /v1/plan/milestones/{id}`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MilestonePatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<bool>,
}

/// `PATCH /v1/plan/key-results/{id}`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyResultDate {
    /// `YYYY-MM-DD`; empty clears (the goal's target is used again).
    pub due_date: String,
}

// ---------------------------------------------------------------- flows (Sankey)

pub const FLOW_PERIODS: &[&str] = &["week", "month", "quarter", "cycle", "custom"];
pub const FLOW_MEASURES: &[&str] = &["hours", "count"];
pub const FLOW_VIEWS: &[&str] = &["activity", "goal"];
pub const ACTIVITY_KINDS: &[&str] = &["tasks", "meetings", "chats", "checkins", "contacts"];

/// A node of the flows: `period`, `area`, `project`, `activity` or `goal`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowNode {
    /// Stable key: `period`, `area:work`, `project:ws:<id>`, `project:none`, `activity:tasks`,
    /// `goal:<id>`, `goal:none`.
    pub id: String,
    pub kind: String,
    pub label: String,
    /// Total that flows through the node.
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowLink {
    pub source: String,
    pub target: String,
    pub value: f64,
}

/// A meeting no rule assigned, with the projects it might belong to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnassignedMeeting {
    /// Event key (calendar id + uid + instance).
    pub key: String,
    pub title: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    pub minutes: u32,
    /// Number of attendees (names stay out of flows).
    #[serde(default)]
    pub attendees: u32,
    /// Project keys a rule could bind it to, best first.
    #[serde(default)]
    pub suggestions: Vec<String>,
}

/// Totals per activity kind (`hours` and `count`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ActivityTotal {
    pub kind: String,
    pub label: String,
    pub count: u32,
    pub hours: f64,
}

/// Flows of one period.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Flows {
    pub period: String,
    /// `YYYY-MM-DD`, inclusive.
    pub from: String,
    pub to: String,
    /// «23–29 нояб 2026», «Ноябрь 2026», «IV кв. 2026», «12 недель с 5 окт».
    pub label: String,
    pub measure: String,
    pub view: String,
    pub nodes: Vec<FlowNode>,
    pub links: Vec<FlowLink>,
    pub totals: Vec<ActivityTotal>,
    /// Sum of all flows in the measure.
    pub total: f64,
}

/// `GET /v1/flows`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowsView {
    pub current: Flows,
    /// The period before, same length (`compare=previous`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<Flows>,
    /// Meetings of the current period without a project.
    #[serde(default)]
    pub unassigned: Vec<UnassignedMeeting>,
    /// Project keys and their names (for «Привязать»).
    #[serde(default)]
    pub projects: Vec<FlowProject>,
    #[serde(default)]
    pub calendar_stale: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlowProject {
    /// `ws:<id>` (workspace project) or `tp:<id>` (outcome without a workspace).
    pub key: String,
    pub name: String,
}

/// A remembered rule that binds meetings to a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeetingRule {
    pub id: String,
    /// `title` (same title), `keyword` (word in the title), `attendee` (email or name), `tag`
    /// (`#tag` in the title or location).
    pub kind: String,
    pub value: String,
    /// `ws:<id>` or `tp:<id>`.
    pub project: String,
    pub created_at: String,
}

/// `POST /v1/flows/rules`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewMeetingRule {
    pub kind: String,
    pub value: String,
    pub project: String,
}

/// `GET /v1/flows/rules`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeetingRules {
    pub rules: Vec<MeetingRule>,
}

/// `POST /v1/flows/observations`: the model phrases observations from the computed flows.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlowObservations {
    pub text: String,
    /// `model` or `template` (the plain text when the model failed or invented numbers).
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback: Option<String>,
}
