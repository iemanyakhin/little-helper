//! Inbox wire types (spec: tasks-capture).

use serde::{Deserialize, Serialize};

/// SSE event name on `GET /v1/inbox/events`.
pub const INBOX_CHANGED: &str = "inbox_changed";

/// Where an item came from: `cli`, `app`, `hotkey`, `telegram`, `api` or `thread` (set only
/// by the agent tool), and a free reference (Telegram message id, thread id).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxSource {
    pub channel: String,
    #[serde(default, rename = "ref", skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}

/// A file attached to an item, stored in the data directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxAttachment {
    pub name: String,
    pub size: u64,
    /// Relative to the data directory, `/`-separated.
    pub path: String,
}

/// A date suggested by the temporal rules from the captured text, resolved against the
/// capture time. Only a suggestion: nothing is scheduled from it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SuggestedDate {
    /// The phrase in the text, e.g. `до пятницы`.
    pub text: String,
    /// `2026-12-04` or `2026-12-02T10:00:00+03:00`; `None` when ambiguous.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// End of a range.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<String>,
    /// `date`, `datetime` or `part_of_day`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub granularity: Option<String>,
    /// RRULE of a recurrence (`value` is its first occurrence).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rrule: Option<String>,
    /// Human form in the text's language, e.g. `пт, 4 дек 2026`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display: Option<String>,
    /// Candidate values of an ambiguous phrase.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub candidates: Vec<String>,
    /// What to ask the user about an ambiguous phrase.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
}

/// One Inbox item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InboxItem {
    pub id: String,
    /// The raw text exactly as captured (or as last edited).
    pub text: String,
    /// `inbox`, `processed` or `trashed`.
    pub status: String,
    pub source: InboxSource,
    pub created_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub attachments: Vec<InboxAttachment>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_due: Option<SuggestedDate>,
    /// A time phrase the rules do not cover (clarified later, never by capture).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncovered: Option<String>,
}

/// A file sent with a capture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewAttachment {
    pub name: String,
    /// File bytes, standard base64.
    pub data_base64: String,
}

/// `POST /v1/inbox` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct NewInboxItem {
    #[serde(default)]
    pub text: String,
    /// Default channel `api`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<InboxSource>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<NewAttachment>,
}

/// `PATCH /v1/inbox/{id}` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct InboxPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

/// `GET /v1/inbox` response.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InboxList {
    pub items: Vec<InboxItem>,
}

/// `DELETE /v1/inbox/{id}` response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxDeleted {
    pub id: String,
}

/// `inbox_changed` event data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InboxChanged {
    /// `created`, `updated` or `deleted`.
    pub change: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<InboxItem>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_ref_wire_name() {
        let s = InboxSource {
            channel: "thread".into(),
            reference: Some("t1".into()),
        };
        assert_eq!(
            serde_json::to_value(&s).unwrap(),
            serde_json::json!({"channel": "thread", "ref": "t1"})
        );
    }
}
