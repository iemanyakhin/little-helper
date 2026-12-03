//! Daily brief and scheduler wire types (spec: daily-brief).

use serde::{Deserialize, Serialize};

use crate::calendar::CalendarEvent;
use crate::lists::RankedAction;
use crate::tasks::{Project, TaskItem};

/// SSE event name of [`BriefReady`] on `GET /v1/briefs/events`.
pub const BRIEF_READY: &str = "brief_ready";

/// The day's calendar in a brief.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BriefCalendar {
    /// Whether any calendar account is connected.
    pub connected: bool,
    /// Some source could not be read; cached events are shown.
    pub stale: bool,
    pub events: Vec<CalendarEvent>,
}

/// Facts of a brief, computed by code (the model only phrases them).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BriefData {
    /// The day the brief is for, `YYYY-MM-DD` in the user's zone.
    pub date: String,
    pub zone: String,
    /// The moment the facts were computed for (RFC 3339 with offset).
    pub as_of: String,
    /// `mon` … `sun`.
    pub weekday: String,
    /// A quiet day (`nudges.quiet_days`): only the brief, no reminders.
    pub quiet_day: bool,
    pub calendar: BriefCalendar,
    /// Open next actions whose due date has passed.
    pub overdue: Vec<TaskItem>,
    /// Open next actions due on the day.
    pub due_today: Vec<TaskItem>,
    /// Waiting items whose follow-up date is the day or has passed.
    pub waiting_due: Vec<TaskItem>,
    /// Up to 5 more next actions in the "what now" order, not already listed above.
    pub suggested: Vec<RankedAction>,
    /// Active projects without a next action.
    pub stalled_projects: Vec<Project>,
    /// Items waiting in the Inbox.
    pub inbox: u32,
    /// Active goals behind schedule, stalled or due for a reflection (part `goals` on).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub goals: Vec<crate::goals::BriefGoal>,
    /// Reminders held back by a quiet day, the daily limit or a missing channel.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reminders: Vec<crate::reminders::BriefReminder>,
    /// People with open waiting items (change add-people-v0), most items first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub waiting_people: Vec<WaitingPerson>,
}

/// A person with open waiting items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitingPerson {
    pub name: String,
    pub open: usize,
}

/// Delivery of a brief to one channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BriefDelivery {
    /// `app`, `telegram`.
    pub channel: String,
    /// `delivered` or `failed`.
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// A stored brief.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Brief {
    pub id: String,
    pub date: String,
    /// `scheduled` or `manual`.
    pub trigger: String,
    pub created_at: String,
    /// `neutral`, `supportive`, `business`, `coach`.
    pub tone: String,
    /// `model` (phrased by the model) or `template` (the plain text built by code).
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Why the template was used instead of the model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback: Option<String>,
    pub text: String,
    pub data: BriefData,
    pub deliveries: Vec<BriefDelivery>,
}

/// `GET /v1/briefs`: newest first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BriefList {
    pub briefs: Vec<Brief>,
}

/// `POST /v1/briefs`: build a brief now (for `date`, default today).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewBrief {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
}

/// SSE `brief_ready`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BriefReady {
    pub id: String,
    pub date: String,
    pub trigger: String,
}

/// One scheduler job (`GET /v1/scheduler/jobs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobInfo {
    pub id: String,
    pub module: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    /// Whether its module (and part) is on.
    pub active: bool,
    /// E.g. `daily 09:00 Europe/Moscow`.
    pub schedule: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_run: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_run: Option<String>,
    /// `ran`, `failed`, `skipped_missed`, `skipped_off`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobList {
    pub jobs: Vec<JobInfo>,
}
