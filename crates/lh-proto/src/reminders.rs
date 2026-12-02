//! Reminder wire types (spec: reminders).

use serde::{Deserialize, Serialize};

/// SSE event name of a delivered [`Reminder`] on `GET /v1/reminders/events`.
pub const REMINDER: &str = "reminder";

/// Kinds: `explicit` (the user asked; works without the productivity module), `action` (a
/// next action with a due time), `waiting` (a follow-up time), `goal` (a goal without
/// movement).
pub const REMINDER_KINDS: &[&str] = &["explicit", "action", "waiting", "goal"];

/// Statuses: `scheduled` (waits for its time), `held` (waits for the end of the quiet hours),
/// `delivered`, `folded` (goes into the next brief), `briefed` (was in a brief), `cancelled`
/// (by the user, or no longer relevant: the item changed or the module is off).
pub const REMINDER_STATUSES: &[&str] = &[
    "scheduled",
    "held",
    "delivered",
    "folded",
    "briefed",
    "cancelled",
];

/// Delivery of a reminder to one channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReminderDelivery {
    /// `app`, `telegram`.
    pub channel: String,
    /// `delivered` or `failed`.
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// A stored reminder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reminder {
    pub id: String,
    /// One of [`REMINDER_KINDS`].
    pub kind: String,
    /// What to remind of (the user's words for `explicit`; built by code, phrased by the model
    /// for `goal`).
    pub text: String,
    /// The task item or goal it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    /// The planned moment (RFC 3339 with the user's offset), computed by code.
    pub due: String,
    /// The time phrase it was computed from (`завтра в 10`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when_text: Option<String>,
    /// One of [`REMINDER_STATUSES`].
    pub status: String,
    /// Why it was held, folded or cancelled: `quiet_hours`, `quiet_day`, `daily_limit`,
    /// `no_channel`, `changed`, `module_off`, `user`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Held until (RFC 3339), the end of the quiet hours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held_until: Option<String>,
    /// Delivered after its time because the Mac slept or the daemon was stopped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub late: bool,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivered_at: Option<String>,
    #[serde(default)]
    pub deliveries: Vec<ReminderDelivery>,
}

/// `GET /v1/reminders`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReminderList {
    pub reminders: Vec<Reminder>,
}

/// `POST /v1/reminders` body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewReminder {
    /// What to remind of. Without `when` the time phrase is taken from this text
    /// («завтра в 10 позвонить Олегу»).
    pub text: String,
    /// An ISO date or datetime, or a phrase resolved by code against now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
}

/// A reminder held back into the brief.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BriefReminder {
    pub id: String,
    pub kind: String,
    pub text: String,
    pub due: String,
}

/// `GET|PUT /v1/goals/{id}/nudges`: a goal's own reminder settings; `None` = as in settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalNudges {
    /// `neutral`, `supportive`, `business`, `coach`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
    /// `review_only`, `weekly`, `every3_days`, `daily`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frequency: Option<String>,
    /// Subset of `app`, `telegram`, `brief`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<Vec<String>>,
}
