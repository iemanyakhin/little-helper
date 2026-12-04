//! Goals (spec: goals; concept §5.15): goals, key results, check-ins, analyses and
//! reflections, with progress computed by the daemon.

use serde::{Deserialize, Serialize};

use crate::{Project, SuggestedDate, TaskItem};

/// SSE event name of `GET /v1/goals/events`.
pub const GOALS_CHANGED: &str = "goals_changed";

pub const GOAL_LEVELS: &[&str] = &["life", "year", "quarter", "project"];
pub const GOAL_AREAS: &[&str] = &["personal", "work"];
pub const GOAL_STATUSES: &[&str] = &["active", "paused", "done", "dropped"];
pub const FRAMEWORKS: &[&str] = &["project_planning", "smart", "okr", "woop", "twelve_week"];

/// An if-then plan («если …, то …»).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IfThen {
    #[serde(rename = "if")]
    pub when: String,
    pub then: String,
}

/// A stored goal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Goal {
    pub id: String,
    pub title: String,
    /// `life`, `year`, `quarter`, `project`.
    pub level: String,
    /// `personal`, `work`.
    pub area: String,
    /// `project_planning`, `smart`, `okr`, `woop`, `twelve_week`.
    pub framework: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// `active`, `paused`, `done`, `dropped`.
    pub status: String,
    /// `YYYY-MM-DD` in the user's zone: progress is measured from here.
    pub start_date: String,
    /// Target date, computed by code from an ISO date or a phrase.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<SuggestedDate>,
    /// Linked task projects (outcomes).
    #[serde(default)]
    pub project_ids: Vec<String>,
    /// The task item that is the goal's next action.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_action_id: Option<String>,
    #[serde(default)]
    pub if_then: Vec<IfThen>,
    /// Reflection RRULE overriding the settings and the framework.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_rrule: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<String>,
}

/// A key result: a metric (start → target, current) or a milestone (done or not).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyResult {
    pub id: String,
    pub goal_id: String,
    /// `metric` or `milestone`.
    pub kind: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<f64>,
    #[serde(default)]
    pub done: bool,
    pub position: i64,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_at: Option<String>,
    /// Own target date `YYYY-MM-DD` (change add-gantt); without it the goal's target is used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
}

/// One progress update.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckIn {
    pub id: String,
    pub goal_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kr_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<bool>,
    /// `YYYY-MM-DD` in the user's zone.
    pub date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub created_at: String,
}

/// A question and the user's answer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuestionAnswer {
    pub question: String,
    pub answer: String,
}

/// A stored reflection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Reflection {
    pub id: String,
    pub goal_id: String,
    /// `YYYY-MM-DD` in the user's zone.
    pub date: String,
    /// `scheduled` (a due reflection) or `on_demand`.
    pub kind: String,
    pub answers: Vec<QuestionAnswer>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    pub created_at: String,
}

/// A key result the model proposes (the user edits the numbers before accepting).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProposedKeyResult {
    pub title: String,
    /// `metric` or `milestone`.
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<f64>,
}

/// The first next action the model proposes; `due` is computed by code from `due_phrase`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProposedAction {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate_min: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_phrase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<SuggestedDate>,
}

/// One framework check (e.g. `measurable_outcome`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameworkCheck {
    pub id: String,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// What an analysis proposes, after validation by code.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refined_title: Option<String>,
    #[serde(default)]
    pub alternatives: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline_phrase: Option<String>,
    /// Computed by code from `deadline_phrase`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<SuggestedDate>,
    #[serde(default)]
    pub key_results: Vec<ProposedKeyResult>,
    #[serde(default)]
    pub obstacles: Vec<String>,
    #[serde(default)]
    pub if_then: Vec<IfThen>,
    #[serde(default)]
    pub checks: Vec<FrameworkCheck>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_action: Option<ProposedAction>,
    #[serde(default)]
    pub questions: Vec<String>,
}

/// A stored analysis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Analysis {
    pub id: String,
    pub goal_id: String,
    /// `pending`, `accepted`, `rejected`.
    pub status: String,
    pub model: String,
    pub proposal: Proposal,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    pub created_at: String,
}

/// Progress of one key result, computed by code.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyResultProgress {
    #[serde(flatten)]
    pub kr: KeyResult,
    /// 0..1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fraction: Option<f64>,
    /// Rounded `fraction × 100`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<u32>,
    /// `up`, `flat`, `down` over the last check-ins.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trend: Option<String>,
    /// Values of the last check-ins, oldest first.
    #[serde(default)]
    pub history: Vec<f64>,
}

/// Progress of a goal, computed by code.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GoalProgress {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fraction: Option<f64>,
    /// `key_results`, `actions` or `none`.
    pub source: String,
    /// Share of time elapsed between start and target date, in percent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_percent: Option<u32>,
    /// `on_track`, `behind`, `no_target` (active goals) or `none`.
    pub schedule: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trend: Option<String>,
    pub stalled: bool,
    /// `YYYY-MM-DD` of the last movement (check-in, done action, creation).
    pub last_movement: String,
    pub days_without_movement: i64,
    pub needs_next_action: bool,
    #[serde(default)]
    pub actions_done: u32,
    #[serde(default)]
    pub actions_total: u32,
    /// Effective reflection RRULE.
    pub review_rrule: String,
    /// `YYYY-MM-DD` of the next reflection (active goals).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_reflection: Option<String>,
    pub reflection_due: bool,
}

/// A goal in a list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoalSummary {
    pub goal: Goal,
    /// Display name of the framework («WOOP®», «Планирование проекта»…).
    pub framework_title: String,
    pub progress: GoalProgress,
    /// Key result rows for the list (title, percent).
    #[serde(default)]
    pub key_results: Vec<KeyResultProgress>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_action: Option<TaskItem>,
}

/// `GET /v1/goals`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoalList {
    pub goals: Vec<GoalSummary>,
}

/// `GET /v1/goals/{id}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoalDetail {
    pub goal: Goal,
    pub framework_title: String,
    pub progress: GoalProgress,
    pub key_results: Vec<KeyResultProgress>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_action: Option<TaskItem>,
    #[serde(default)]
    pub projects: Vec<Project>,
    /// Newest first.
    #[serde(default)]
    pub checkins: Vec<CheckIn>,
    /// Newest first.
    #[serde(default)]
    pub analyses: Vec<Analysis>,
    /// Newest first.
    #[serde(default)]
    pub reflections: Vec<Reflection>,
    /// Questions of the next reflection (framework, `nudges.reflection.format`).
    #[serde(default)]
    pub reflection_questions: Vec<String>,
}

/// A key result to create.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewKeyResult {
    pub title: String,
    /// `metric` (default) or `milestone`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<f64>,
}

/// `POST /v1/goals`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewGoal {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub framework: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// ISO date or a phrase («к маю»), resolved by code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub project_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_action_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub key_results: Vec<NewKeyResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_rrule: Option<String>,
}

/// `PATCH /v1/goals/{id}`: absent fields stay; an empty string clears an optional field.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct GoalPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub framework: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_action_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub if_then: Option<Vec<IfThen>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_rrule: Option<String>,
}

/// `PATCH /v1/goals/{id}/key-results/{kr}`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct KeyResultPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Own target date `YYYY-MM-DD` (change add-gantt); empty clears.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<f64>,
}

/// `POST /v1/goals/{id}/checkins`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewCheckIn {
    /// Key result id or title; may be omitted when the goal has one key result.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kr: Option<String>,
    /// New current value of a metric.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    /// Milestone done (or reopened with `false`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done: Option<bool>,
    /// ISO date or a phrase («вчера»); default today.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// `POST /v1/goals/{id}/checkins` answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckInOutcome {
    pub checkin: CheckIn,
    pub detail: GoalDetail,
}

/// `POST /v1/goals/{id}/analyze`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalyzeRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// Edits of the next action when accepting.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ActionEdit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    /// ISO date or phrase; empty clears.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate_min: Option<u32>,
}

/// `POST /v1/goals/{id}/analyses/{aid}/accept`: absent parts take the proposal.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AcceptAnalysis {
    /// New wording (e.g. the refined title or an alternative); absent keeps the title.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Take the proposal's refined title.
    #[serde(default)]
    pub use_refined_title: bool,
    /// ISO date or phrase overriding the proposed target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_results: Option<Vec<NewKeyResult>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub if_then: Option<Vec<IfThen>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_action: Option<ActionEdit>,
    #[serde(default)]
    pub skip_next_action: bool,
}

/// `POST /v1/goals/{id}/reflections`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NewReflection {
    pub answers: Vec<QuestionAnswer>,
    /// `scheduled` or `on_demand` (default: `scheduled` when due, else `on_demand`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Ask the model for a summary (default true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summarize: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// `POST /v1/goals/{id}/reflections` answer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReflectionOutcome {
    pub reflection: Reflection,
    pub detail: GoalDetail,
}

/// SSE `goals_changed`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GoalsChanged {
    /// `created`, `updated`, `deleted`.
    pub change: String,
    pub id: String,
}

/// A goal line of the morning brief.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BriefGoal {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub percent: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_percent: Option<u32>,
    pub behind: bool,
    pub stalled: bool,
    pub days_without_movement: i64,
    pub reflection_due: bool,
}
