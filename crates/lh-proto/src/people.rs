//! People wire types (change add-people-v0; specs: people, cli-people, desktop-people).
//!
//! `/v1/people*`: typed entities (person, org, topic) with aliases, merge and split; a person
//! page with facts, interactions, waiting items and meetings; interactions; capture proposals
//! («встретил Ивана, он ищет дизайнера») that change nothing until accepted. Dates are computed
//! by the daemon (lh-time), never by a model.

use serde::{Deserialize, Serialize};

use crate::calendar::CalendarEvent;
use crate::{MemoryFact, TaskItem};

/// Entity kinds.
pub const ENTITY_KINDS: &[&str] = &["person", "org", "topic"];
/// Interaction kinds: встреча, разговор, сообщение.
pub const INTERACTION_KINDS: &[&str] = &["meeting", "conversation", "message"];

/// SSE event name of `GET /v1/people/changes` (data: [`PeopleChanged`]).
pub const PEOPLE_CHANGED: &str = "people_changed";

/// One row of the people list (and the head of a person page). Computed by code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonSummary {
    pub id: String,
    /// `person`, `org` or `topic`.
    pub kind: String,
    pub name: String,
    /// Every other name of the person, merged entities included.
    #[serde(default)]
    pub aliases: Vec<String>,
    pub private: bool,
    /// Date `YYYY-MM-DD` of the last past interaction or calendar meeting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_contact: Option<String>,
    /// Days from `last_contact` to today (user's zone).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days_since_contact: Option<i64>,
    /// Past interactions and calendar meetings.
    #[serde(default)]
    pub contact_count: usize,
    /// Open waiting items (status `waiting`) on this person.
    #[serde(default)]
    pub open_waiting: usize,
    /// Start of the next calendar meeting with the person (RFC 3339 or date).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_meeting: Option<String>,
}

/// `GET /v1/people?kind=&q=`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeopleList {
    pub people: Vec<PersonSummary>,
    /// Today in the user's zone (what `days_since_contact` counts from).
    pub today: String,
}

/// An entity merged into the person (kept for provenance; split undoes it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MergedEntity {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merged_at: Option<String>,
}

/// A person (entity) reference inside an interaction.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonRef {
    pub id: String,
    pub name: String,
}

/// Where an interaction came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InteractionSource {
    Manual,
    Calendar { event_id: String },
    Telegram { message_id: String },
    Chat { thread_id: String, seq: u64 },
}

/// A meeting, conversation or message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InteractionView {
    pub id: String,
    /// One of [`INTERACTION_KINDS`].
    pub kind: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// Root entities of the people (merged ones as their root).
    pub people: Vec<PersonRef>,
    #[serde(default)]
    pub note: String,
    pub source: InteractionSource,
    pub private: bool,
    pub recorded_at: String,
}

/// `GET /v1/people/{ref}`: the person page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersonDetail {
    pub person: PersonSummary,
    #[serde(default)]
    pub emails: Vec<String>,
    /// Entities merged into this one.
    #[serde(default)]
    pub merged: Vec<MergedEntity>,
    /// Current facts about the person, newest first, each with its source.
    #[serde(default)]
    pub facts: Vec<MemoryFact>,
    /// Newest first.
    #[serde(default)]
    pub interactions: Vec<InteractionView>,
    /// Open waiting items on the person (productivity module on; else empty).
    #[serde(default)]
    pub waiting: Vec<TaskItem>,
    /// Calendar meetings with the person in the next 30 days.
    #[serde(default)]
    pub upcoming: Vec<CalendarEvent>,
    pub today: String,
}

/// `POST /v1/people`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct NewPerson {
    pub name: String,
    /// Default `person`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub emails: Vec<String>,
    /// Default: `true` for persons, `false` otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private: Option<bool>,
}

/// `PATCH /v1/people/{id}`: absent fields keep their value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PersonPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private: Option<bool>,
}

/// `POST /v1/people/{id}/aliases`: add and remove names and emails.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AliasChange {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add_emails: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove_emails: Vec<String>,
}

/// `POST /v1/people/{id}/merge`: merge `from` (id or name) into `{id}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct MergeRequest {
    pub from: String,
}

/// `POST /v1/people/{id}/notes`: a fact about the person (private unless `private: false`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PersonNote {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub private: Option<bool>,
}

/// `POST /v1/people/interactions`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct NewInteraction {
    /// One of [`INTERACTION_KINDS`] (default `conversation`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Entity ids or names (each must resolve to exactly one entity).
    pub people: Vec<String>,
    /// `YYYY-MM-DD`; or `when`; neither: today.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// A phrase («вчера», «в прошлый вторник») the daemon turns into a date.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<InteractionSource>,
}

/// An ambiguous or unknown name: the candidates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ambiguous {
    pub name: String,
    pub candidates: Vec<PersonRef>,
}

/// `GET /v1/people/resolve?name=&kind=`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolved {
    /// `one`, `many` or `none`.
    pub status: String,
    #[serde(default)]
    pub candidates: Vec<PersonRef>,
}

/// `POST /v1/people/capture`: a phrase about a contact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct CaptureRequest {
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<InteractionSource>,
}

/// One person mentioned in a capture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposedPerson {
    /// The name as the model gave it (nominative where it could).
    pub name: String,
    /// The entity the name resolves to (exact or by stems); `None`: new person or ambiguous.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Every match when ambiguous (the user picks one), else empty.
    #[serde(default)]
    pub candidates: Vec<PersonRef>,
}

/// A fact proposed about one of the proposal's people.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposedFact {
    /// Index into [`PeopleProposal::people`].
    pub person: usize,
    pub text: String,
}

/// A capture waiting for review: nothing is stored until it is accepted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeopleProposal {
    pub id: String,
    pub text: String,
    pub kind: String,
    /// Computed by code from `when` (today when the text names no time).
    pub date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<String>,
    pub people: Vec<ProposedPerson>,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub facts: Vec<ProposedFact>,
    pub source: InteractionSource,
    pub model: String,
    pub created_at: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// `GET /v1/people/proposals`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProposalList {
    pub proposals: Vec<PeopleProposal>,
}

/// The user's choice for one proposed person on accept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonChoice {
    /// An existing entity id; `None` creates a new private person named `name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
}

/// `POST /v1/people/proposals/{id}/accept`: optional edits; absent fields keep the proposal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AcceptProposal {
    /// One choice per proposed person, in order (required when a person is ambiguous).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub people: Option<Vec<PersonChoice>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facts: Option<Vec<ProposedFact>>,
}

/// What an accept stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProposalAccepted {
    pub interaction: InteractionView,
    /// Persons created by the accept.
    #[serde(default)]
    pub created: Vec<PersonRef>,
    #[serde(default)]
    pub facts: Vec<MemoryFact>,
}

/// SSE data of [`PEOPLE_CHANGED`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeopleChanged {
    /// Bumped on every change of people, interactions or proposals.
    pub version: u64,
}

/// `POST /v1/people/{id}/prepare` (change people-ux-p1): a brief before a meeting. Every
/// list is computed by code from the person page; only `summary` and `topics` are phrased by a
/// model, and they are absent when no model may see the person (private and the model is not
/// local) or the model did not answer (`note` says why).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PersonPrep {
    pub person: PersonSummary,
    /// The next calendar meeting with the person (within 30 days), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meeting: Option<CalendarEvent>,
    /// Current facts, newest first (at most 10).
    #[serde(default)]
    pub facts: Vec<MemoryFact>,
    /// Open waiting items on the person.
    #[serde(default)]
    pub waiting: Vec<TaskItem>,
    /// The last interactions, newest first (at most 3).
    #[serde(default)]
    pub recent: Vec<InteractionView>,
    /// Two or three sentences by the model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    /// What to discuss, by the model.
    #[serde(default)]
    pub topics: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Why there is no model text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// `DELETE /v1/people/{ref}?now=true|false` (change people-delete): the person (with every
/// entity merged into it) is gone from people, memory and model context at once. Unless
/// `now`, the deleted data waits in a local trash until `restore_until` for
/// `POST /v1/people/{id}/restore`, then it is purged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonDeleted {
    /// The root entity id (restore by it).
    pub id: String,
    pub name: String,
    pub deleted_at: String,
    /// When the trash entry is purged; absent with `now` (nothing to restore).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restore_until: Option<String>,
    /// Facts about the person that were erased (every version).
    pub facts: usize,
    /// Interactions with only this person, removed.
    pub interactions_removed: usize,
    /// Interactions with other people too, kept without this person.
    pub interactions_detached: usize,
}

/// One entry of `GET /v1/people/deleted`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeletedPerson {
    pub id: String,
    pub name: String,
    pub deleted_at: String,
    pub restore_until: String,
}

/// `GET /v1/people/deleted`, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DeletedPeople {
    pub people: Vec<DeletedPerson>,
}

/// One calendar meeting of a day with the known persons among its attendees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeetingPeople {
    /// The calendar event (`calendar_id`, `uid`, `instance` identify it).
    pub calendar_id: String,
    pub uid: String,
    pub instance: String,
    pub title: String,
    pub start: String,
    /// Known persons attending (root entities), by name.
    pub people: Vec<PersonRef>,
}

/// `GET /v1/people/meetings?date=YYYY-MM-DD` (change today-meeting-prep): the day's meetings
/// (default today) that have at least one known person, matched by code (attendee email of
/// the person, or a name that resolves to exactly that person).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DayMeetings {
    pub date: String,
    pub meetings: Vec<MeetingPeople>,
}
