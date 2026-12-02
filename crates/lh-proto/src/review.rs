//! Weekly review wire types (spec: weekly-review).

use serde::{Deserialize, Serialize};

/// SSE event name of [`ReviewReady`] on `GET /v1/reviews/events`.
pub const REVIEW_READY: &str = "review_ready";

/// Steps of a review, in order (`goals` only while the part `goals` is on).
pub const REVIEW_STEPS: &[&str] = &[
    "inbox", "actions", "waiting", "projects", "someday", "calendar", "goals",
];

/// Kinds of proposals.
pub const PROPOSAL_KINDS: &[&str] = &["complete", "defer", "drop", "next_action"];

/// One change the user may accept: computed by code, applied only on accept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewProposal {
    /// Unique within the review (`1`, `2`, …).
    pub id: String,
    /// One of [`PROPOSAL_KINDS`].
    pub kind: String,
    /// What it is shown as, in the UI language.
    pub label: String,
    /// A `defer` proposal's new date (`YYYY-MM-DD`, computed by code); accept may override it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// Accept needs a `title` (the new next action).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub needs_title: bool,
    /// `pending`, `accepted`, `skipped` or `failed`.
    pub status: String,
    /// What accept did, e.g. the id of a created item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// A thing a step looks at: an Inbox item, a task item, a project, an event or a goal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewEntry {
    /// `inbox`, `item`, `project`, `event` or `goal`.
    pub kind: String,
    pub id: String,
    pub title: String,
    /// One line of facts (due date, person, progress), in the UI language.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proposals: Vec<ReviewProposal>,
}

/// One step of the review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewStep {
    /// One of [`REVIEW_STEPS`].
    pub id: String,
    pub title: String,
    /// The question of the step (code template in the UI language).
    pub question: String,
    /// A fact line for the whole step, e.g. the oldest Inbox item's age.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    pub entries: Vec<ReviewEntry>,
    /// The user marked the step as gone through.
    #[serde(default)]
    pub done: bool,
}

/// What a review changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewOutcome {
    pub accepted: u32,
    pub skipped: u32,
    pub failed: u32,
    pub completed: u32,
    pub deferred: u32,
    pub dropped: u32,
    pub next_actions: u32,
}

/// Delivery of the review prompt to one channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewDelivery {
    /// `app`, `telegram`.
    pub channel: String,
    /// `delivered` or `failed`.
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// A stored review session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Review {
    pub id: String,
    /// `open`, `done` or `abandoned`.
    pub status: String,
    /// `scheduled` or `manual`.
    pub trigger: String,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<String>,
    /// The moment the facts were computed for (RFC 3339 with offset).
    pub as_of: String,
    /// `neutral`, `supportive`, `business`, `coach`.
    pub tone: String,
    /// The summary and the questions: phrased by the model, or the plain text by code.
    pub intro: String,
    /// `model` or `template`.
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Why the plain text was used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback: Option<String>,
    pub steps: Vec<ReviewStep>,
    pub outcome: ReviewOutcome,
    #[serde(default)]
    pub deliveries: Vec<ReviewDelivery>,
}

/// `GET /v1/reviews`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewList {
    pub reviews: Vec<Review>,
}

/// `POST /v1/reviews` body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewReview {
    /// Start a new review even when one is open (the open one is abandoned).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fresh: bool,
}

/// `POST /v1/reviews/{id}/proposals/{pid}/accept` body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcceptProposal {
    /// The next action (for `next_action`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Another date for `defer`: an ISO date or a phrase resolved by code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

/// `review_ready`: a scheduled review was prepared.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewReady {
    pub id: String,
    pub trigger: String,
}
