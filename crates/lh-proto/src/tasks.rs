//! Clarify and task wire types (spec: tasks-clarify).

use serde::{Deserialize, Serialize};

use crate::inbox::{InboxItem, SuggestedDate};

/// What an Inbox item turns into (neutral names, concept §11).
pub const CLARIFY_KINDS: &[&str] = &[
    "action",
    "project",
    "waiting",
    "someday",
    "reference",
    "trash",
];

/// Statuses of task items.
pub const TASK_STATUSES: &[&str] = &["next", "waiting", "someday", "reference", "done", "trashed"];

/// Statuses of projects.
pub const PROJECT_STATUSES: &[&str] = &["active", "someday", "done", "dropped"];

/// The fields of a card: what accept creates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ClarifyFields {
    /// One of [`CLARIFY_KINDS`].
    pub kind: String,
    /// The next physical action, verb first (for `action`, `project`, `waiting`); the title
    /// of a `someday` or `reference` item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_action: Option<String>,
    /// Desired outcome of the project the action belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// e.g. `@телефон`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    /// The time phrase from the text the due date was computed from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_phrase: Option<String>,
    /// Due date (follow-up date for `waiting`), computed by code; ambiguous: candidates and a
    /// question, no value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<SuggestedDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting_on: Option<String>,
    /// `low`, `medium` or `high`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate_min: Option<u32>,
}

/// A choice for an ambiguous due date that can be remembered as a time rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleOption {
    pub value: String,
    pub rule_marker: String,
}

/// A stored suggestion for one Inbox item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClarifySuggestion {
    pub inbox_id: String,
    /// The item text the suggestion was made for (a different current text makes it stale).
    pub for_text: String,
    #[serde(flatten)]
    pub fields: ClarifyFields,
    /// An action of two minutes or less: do it now.
    #[serde(default)]
    pub two_minute: bool,
    /// The project already exists (accept links to it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    /// One sentence from the model for the card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rule_options: Vec<RuleOption>,
    pub model: String,
    pub created_at: String,
    /// All parts when the item holds two or more independent actions (spec: tasks-clarify,
    /// "Split suggestions"); the flat fields above are part 1. Empty for a single part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<ClarifyPart>,
    /// Words of the item are in no part (see `warnings`): batch accept leaves it for the user.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub incomplete: bool,
}

impl ClarifySuggestion {
    /// Every part: `parts`, or part 1 from the flat fields.
    pub fn all_parts(&self) -> Vec<ClarifyPart> {
        if self.parts.is_empty() {
            vec![ClarifyPart {
                text: None,
                fields: self.fields.clone(),
                two_minute: self.two_minute,
                project_id: self.project_id.clone(),
                reason: self.reason.clone(),
                rule_options: self.rule_options.clone(),
                warnings: Vec::new(),
            }]
        } else {
            self.parts.clone()
        }
    }

    /// Store these parts: part 1 in the flat fields, `parts` only for two or more.
    pub fn set_parts(&mut self, parts: Vec<ClarifyPart>) {
        let first = parts.first().cloned().unwrap_or_default();
        self.fields = first.fields;
        self.two_minute = first.two_minute;
        self.project_id = first.project_id;
        self.reason = first.reason;
        self.rule_options = first.rule_options;
        self.parts = if parts.len() > 1 { parts } else { Vec::new() };
    }
}

/// One independent action of a split Inbox item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ClarifyPart {
    /// The fragment of the item text this part comes from (verbatim).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(flatten)]
    pub fields: ClarifyFields,
    #[serde(default)]
    pub two_minute: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rule_options: Vec<RuleOption>,
    /// Warnings of this part (also in the suggestion's `warnings`, prefixed `part N:`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// An Inbox item with its suggestion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClarifyCard {
    pub item: InboxItem,
    pub suggestion: ClarifySuggestion,
}

/// Edits on accept: `None` keeps the suggested value, an empty string (or estimate 0) clears it.
/// `due`: an ISO date or datetime, or a phrase the temporal rules resolve against now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ClarifyEdit {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_action: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting_on: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate_min: Option<u32>,
}

impl ClarifyEdit {
    pub fn is_empty(&self) -> bool {
        self == &ClarifyEdit::default()
    }
}

/// `POST /v1/inbox/{id}/accept` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AcceptRequest {
    #[serde(default, skip_serializing_if = "ClarifyEdit::is_empty")]
    pub edit: ClarifyEdit,
    /// Store the action as already done (two-minute rule).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub done: bool,
    /// The chosen candidate of an ambiguous due date becomes a time rule in memory.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub remember_rule: bool,
    /// Edits of single parts of a split card; `edit`, `done` and `remember_rule` above apply to
    /// part 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<PartEdit>,
}

/// Edits of one part on accept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PartEdit {
    /// 1-based part number.
    pub part: usize,
    #[serde(default, skip_serializing_if = "ClarifyEdit::is_empty")]
    pub edit: ClarifyEdit,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub done: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub remember_rule: bool,
}

/// `POST /v1/inbox/{id}/reject` body (optional): only this part (1-based) of the card.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RejectRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<usize>,
}

/// An actionable or kept item produced by clarification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskItem {
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    /// One of [`TASK_STATUSES`].
    pub status: String,
    #[serde(default)]
    pub contexts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimate_min: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<SuggestedDate>,
    /// Hidden from next actions until then (spec: tasks-lists).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub defer_until: Option<SuggestedDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting_on: Option<String>,
    /// The person entity `waiting_on` resolved to (change add-people-v0); `waiting_on` stays
    /// for compatibility and display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting_person_id: Option<String>,
    /// The Inbox item it came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inbox_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<String>,
    /// Planned start `YYYY-MM-DD` on the plan (change add-gantt); the due date stays the end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planned_start: Option<String>,
    /// Confirmed dependencies: ids of items that must be done first (change add-gantt).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked_by: Vec<String>,
}

/// A multi-step outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub outcome: String,
    /// One of [`PROJECT_STATUSES`].
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<String>,
}

/// What an accept did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClarifyOutcome {
    pub inbox: InboxItem,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<TaskItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<Project>,
    /// The edits were kept as a correction example.
    #[serde(default)]
    pub example_saved: bool,
    /// A time rule was stored in memory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_fact_id: Option<String>,
    /// What was accepted but not done as asked, e.g. `remember_rule` on an ambiguity that has
    /// no rule to remember.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// Every created item of a multi-part accept (`item` is the first); empty for one part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<TaskItem>,
    /// Every project of a multi-part accept; empty for one part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<Project>,
}

/// `POST /v1/inbox/clarify` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BatchClarifyRequest {
    /// These items (default: every Inbox item without a fresh suggestion).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<String>,
    /// At most this many items (default 20, max 50).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
    /// Clarify again items that already have a fresh suggestion.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub refresh: bool,
}

/// A failed item of a batch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BatchError {
    pub id: String,
    pub code: String,
    pub message: String,
}

/// `POST /v1/inbox/clarify` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ClarifyBatch {
    pub cards: Vec<ClarifyCard>,
    #[serde(default)]
    pub errors: Vec<BatchError>,
}

/// `POST /v1/inbox/accept` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BatchAcceptRequest {
    pub ids: Vec<String>,
}

/// `POST /v1/inbox/accept` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct AcceptBatch {
    pub outcomes: Vec<ClarifyOutcome>,
    #[serde(default)]
    pub errors: Vec<BatchError>,
}

/// `GET /v1/inbox/suggestions` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct CardList {
    pub cards: Vec<ClarifyCard>,
}

/// `POST /v1/inbox/{id}/reject` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rejected {
    pub id: String,
    /// The rejected part; the rest of the card stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<usize>,
}

/// `GET /v1/tasks` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TaskList {
    pub items: Vec<TaskItem>,
}

/// `GET /v1/projects` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProjectList {
    pub projects: Vec<Project>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestion_is_flat_on_the_wire() {
        let s = ClarifySuggestion {
            inbox_id: "i".into(),
            for_text: "t".into(),
            fields: ClarifyFields {
                kind: "action".into(),
                context: Some("@дом".into()),
                ..ClarifyFields::default()
            },
            two_minute: false,
            project_id: None,
            reason: None,
            warnings: vec![],
            rule_options: vec![],
            model: "m".into(),
            created_at: "c".into(),
            parts: vec![],
            incomplete: false,
        };
        let v = serde_json::to_value(&s).unwrap();
        assert_eq!(v["kind"], "action");
        assert_eq!(v["context"], "@дом");
        let back: ClarifySuggestion = serde_json::from_value(v).unwrap();
        assert_eq!(back, s);
        assert_eq!(
            serde_json::to_value(AcceptRequest::default()).unwrap(),
            serde_json::json!({})
        );
    }
}
