//! People in the daemon (change add-people-v0; spec: people): typed entities and interactions
//! in the memory graph, the person page computed by code (last contact, contact count, open
//! waiting items, upcoming meetings from calendar attendees), capture proposals reviewed by the
//! user, the migration of fact entity names, and the privacy rules for model calls.

use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use jiff::civil::Date;
use lh_calendar::{Range, day_start};
use lh_memory::people::{
    self as core, Directory, Entity, EntityKind, Interaction, InteractionKind, Resolution,
};
use lh_memory::{Fact, Filter, Kind, NewFact, Source};
use lh_models::{ChatRequest, Message};
use lh_proto::calendar::CalendarEvent;
use lh_proto::people::{
    AcceptProposal, AliasChange, DayMeetings, DeletedPeople, DeletedPerson, InteractionSource,
    InteractionView, MeetingPeople, MergedEntity, NewInteraction, NewPerson, PeopleList,
    PeopleProposal, PersonDeleted, PersonDetail, PersonPatch, PersonPrep, PersonRef, PersonSummary,
    ProposalAccepted, ProposedFact, ProposedPerson, Resolved,
};
use lh_proto::{MemoryFact, TaskItem};
use serde_json::{Value, json};
use tokio::sync::watch;

use crate::calendar::{Calendar, Found, Gathered};
use crate::memory::{Memory, MemoryError};
use crate::store::Store;
use crate::temporal::TimeCtx;
use crate::threads::Threads;

/// Upcoming meetings shown on a person page: the next this many days.
pub const UPCOMING_DAYS: i64 = 30;
/// How long a deleted person can be restored (change people-delete); then the trash entry
/// is purged. Short on purpose: deleting a person is usually about privacy.
pub const KEEP_DELETED_DAYS: i64 = 7;
const DAY_US: i64 = 86_400_000_000;
/// Past calendar meetings count as contacts this far back.
pub const PAST_DAYS: i64 = 365;
/// Longest wait for a capture answer.
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(120);
/// Longest capture text in characters.
pub const MAX_CAPTURE_CHARS: usize = 2000;
/// Facts and interactions in a meeting brief.
const PREP_FACTS: usize = 10;
const PREP_RECENT: usize = 3;
const PREP_SYSTEM: &str = "Ты помогаешь подготовиться к встрече с человеком. По карточке ниже напиши summary — 2–3 коротких предложения по-русски: кто это и что сейчас важно, — и topics — 2–4 темы, которые стоит обсудить. Используй только факты из карточки, ничего не выдумывай; даты не пересчитывай.";

/// The JSON answer of the meeting brief model.
pub fn prep_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "summary": {"type": "string"},
            "topics": {"type": "array", "items": {"type": "string"}}
        },
        "required": ["summary", "topics"],
        "additionalProperties": false
    })
}

/// `(summary, topics)` from the model answer; `None` when it is not the asked JSON.
pub fn parse_prep(answer: &str) -> Option<(String, Vec<String>)> {
    let t = answer.trim();
    let t = t
        .strip_prefix("```json")
        .or_else(|| t.strip_prefix("```"))
        .map(|x| x.trim_end_matches("```"))
        .unwrap_or(t);
    let v: Value = serde_json::from_str(t.trim()).ok()?;
    let summary = v.get("summary")?.as_str()?.trim().to_string();
    if summary.is_empty() {
        return None;
    }
    let topics = v
        .get("topics")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|x| !x.is_empty())
                .take(4)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    Some((summary, topics))
}

#[derive(Debug)]
pub enum PeopleError {
    Invalid(String),
    NotFound(String),
    /// A name matches several entities.
    Ambiguous(String, Vec<PersonRef>),
    Internal(String),
}

impl std::fmt::Display for PeopleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PeopleError::Invalid(m) | PeopleError::NotFound(m) | PeopleError::Internal(m) => {
                f.write_str(m)
            }
            PeopleError::Ambiguous(m, c) => {
                let names: Vec<String> =
                    c.iter().map(|p| format!("{} ({})", p.name, p.id)).collect();
                write!(f, "{m}: {}", names.join(", "))
            }
        }
    }
}

impl From<MemoryError> for PeopleError {
    fn from(e: MemoryError) -> Self {
        match e {
            MemoryError::NotFound(m) => PeopleError::NotFound(m),
            MemoryError::Invalid(m) | MemoryError::Conflict(m) => PeopleError::Invalid(m),
            MemoryError::Internal(m) => PeopleError::Internal(m),
        }
    }
}

impl From<lh_memory::Error> for PeopleError {
    fn from(e: lh_memory::Error) -> Self {
        MemoryError::from(e).into()
    }
}

impl From<crate::store::StoreError> for PeopleError {
    fn from(e: crate::store::StoreError) -> Self {
        PeopleError::Internal(e.to_string())
    }
}

pub type Result<T, E = PeopleError> = std::result::Result<T, E>;

/// Wire form of an interaction source.
pub fn wire_source(s: &core::InteractionSource) -> InteractionSource {
    match s.clone() {
        core::InteractionSource::Manual => InteractionSource::Manual,
        core::InteractionSource::Calendar { event_id } => InteractionSource::Calendar { event_id },
        core::InteractionSource::Telegram { message_id } => {
            InteractionSource::Telegram { message_id }
        }
        core::InteractionSource::Chat { thread_id, seq } => {
            InteractionSource::Chat { thread_id, seq }
        }
    }
}

pub fn core_source(s: &InteractionSource) -> core::InteractionSource {
    match s.clone() {
        InteractionSource::Manual => core::InteractionSource::Manual,
        InteractionSource::Calendar { event_id } => core::InteractionSource::Calendar { event_id },
        InteractionSource::Telegram { message_id } => {
            core::InteractionSource::Telegram { message_id }
        }
        InteractionSource::Chat { thread_id, seq } => {
            core::InteractionSource::Chat { thread_id, seq }
        }
    }
}

fn person_ref(e: &Entity) -> PersonRef {
    PersonRef {
        id: e.id.clone(),
        name: e.name.clone(),
    }
}

/// Wire form of an interaction.
pub fn interaction_view(dir: &Directory, i: &Interaction) -> InteractionView {
    InteractionView {
        id: i.id.clone(),
        kind: i.kind.as_str().into(),
        date: i.date.clone(),
        people: dir.people_of(i).into_iter().map(person_ref).collect(),
        note: i.note.clone(),
        source: wire_source(&i.source),
        private: i.private,
        recorded_at: i.recorded_at.clone(),
    }
}

/// Everything the computations need, read at once.
#[derive(Clone)]
pub struct Snapshot {
    pub dir: Directory,
    pub interactions: Vec<Interaction>,
    pub facts: Vec<Fact>,
    /// Calendar meetings in [today − 365 d, today + 30 d] (productivity module on).
    pub events: Vec<CalendarEvent>,
    /// Open waiting items (productivity module on).
    pub waiting: Vec<TaskItem>,
    pub today: String,
}

/// The composer and calendar id of an event.
pub fn event_key(e: &CalendarEvent) -> String {
    crate::composer::event_id(e)
}

fn event_date(e: &CalendarEvent) -> String {
    e.start.chars().take(10).collect()
}

impl Snapshot {
    /// Whether the event has an attendee that is the person `root` (email of the group, or a
    /// name that resolves exactly to the root alone).
    pub fn attends(&self, root: &str, e: &CalendarEvent) -> bool {
        let emails = self.dir.group_emails(root);
        e.attendees.iter().any(|a| {
            a.email.as_ref().is_some_and(|m| emails.contains(m))
                || a.name.as_ref().is_some_and(|n| {
                    self.dir.resolve_exact(n, Some(EntityKind::Person)).one() == Some(root)
                })
        })
    }

    /// Calendar meetings with the person, oldest first.
    pub fn meetings(&self, root: &str) -> Vec<&CalendarEvent> {
        self.events
            .iter()
            .filter(|e| e.status != "cancelled" && self.attends(root, e))
            .collect()
    }

    pub fn waiting_of(&self, root: &str) -> Vec<&TaskItem> {
        let ids = self.dir.group_ids(root);
        self.waiting
            .iter()
            .filter(|it| match &it.waiting_person_id {
                Some(p) => self.dir.root(p).is_some_and(|r| r.id == root) || ids.contains(p),
                None => it.waiting_on.as_deref().is_some_and(|w| {
                    self.dir.resolve_exact(w, Some(EntityKind::Person)).one() == Some(root)
                }),
            })
            .collect()
    }

    /// Last contact, count, open waiting, next meeting of one root entity.
    pub fn summary(&self, e: &Entity) -> PersonSummary {
        let root = &e.id;
        let own = self.dir.interactions_of(root, &self.interactions);
        let recorded: BTreeSet<String> = own
            .iter()
            .filter_map(|i| match &i.source {
                core::InteractionSource::Calendar { event_id } => Some(event_id.clone()),
                _ => None,
            })
            .collect();
        let meetings = self.meetings(root);
        let mut dates: Vec<String> = own.iter().map(|i| i.date.clone()).collect();
        dates.extend(
            meetings
                .iter()
                .filter(|m| !recorded.contains(&event_key(m)))
                .map(|m| event_date(m)),
        );
        let c = core::contact(dates, &self.today);
        let next = meetings
            .iter()
            .find(|m| event_date(m) >= self.today && !m.start.is_empty())
            .map(|m| m.start.clone());
        let names = self.dir.group_names(root);
        PersonSummary {
            id: e.id.clone(),
            kind: e.kind.as_str().into(),
            name: e.name.clone(),
            aliases: names.into_iter().skip(1).collect(),
            private: self.dir.group_private(root),
            last_contact: c.last,
            days_since_contact: c.days_ago,
            contact_count: c.count,
            open_waiting: self.waiting_of(root).len(),
            next_meeting: next,
        }
    }

    /// Current facts about the person, newest first.
    pub fn facts_of(&self, root: &str) -> Vec<&Fact> {
        self.facts
            .iter()
            .filter(|f| f.is_current() && self.dir.fact_is_about(root, f))
            .collect()
    }

    pub fn detail(&self, root: &str) -> Option<PersonDetail> {
        let e = self.dir.get(root)?;
        let group = self.dir.group(root);
        let mut emails: Vec<String> = self.dir.group_emails(root).into_iter().collect();
        emails.sort();
        Some(PersonDetail {
            person: self.summary(e),
            emails,
            merged: group
                .iter()
                .skip(1)
                .map(|m| MergedEntity {
                    id: m.id.clone(),
                    name: m.name.clone(),
                    aliases: m.aliases.clone(),
                    merged_at: m.merged_at.clone(),
                })
                .collect(),
            facts: self
                .facts_of(root)
                .into_iter()
                .cloned()
                .map(crate::memory::wire)
                .collect(),
            interactions: self
                .dir
                .interactions_of(root, &self.interactions)
                .into_iter()
                .map(|i| interaction_view(&self.dir, i))
                .collect(),
            waiting: self.waiting_of(root).into_iter().cloned().collect(),
            upcoming: self
                .meetings(root)
                .into_iter()
                .filter(|m| event_date(m) >= self.today)
                .cloned()
                .collect(),
            today: self.today.clone(),
        })
    }

    /// The person page as text for a model (tools, `@` references): private persons and
    /// private facts and interactions only when `local` (spec: people, "Private by default").
    /// `None` when the person is private and the model is not local.
    pub fn card_for_model(&self, root: &str, local: bool) -> Option<String> {
        let d = self.detail(root)?;
        if d.person.private && !local {
            return None;
        }
        let p = &d.person;
        let mut s = format!("Человек: {} (id {})", p.name, p.id);
        if !p.aliases.is_empty() {
            s.push_str(&format!("\nдругие имена: {}", p.aliases.join(", ")));
        }
        match (&p.last_contact, p.days_since_contact) {
            (Some(l), Some(n)) => s.push_str(&format!(
                "\nпоследний контакт: {l} ({n} дн. назад; посчитано кодом), контактов: {}",
                p.contact_count
            )),
            _ => s.push_str("\nконтактов не было"),
        }
        let facts: Vec<&MemoryFact> = d.facts.iter().filter(|f| local || !f.private).collect();
        for f in facts.iter().take(20) {
            s.push_str(&format!("\n- факт: {}", f.text));
        }
        for i in d
            .interactions
            .iter()
            .filter(|i| local || !i.private)
            .take(10)
        {
            let kind = match i.kind.as_str() {
                "meeting" => "встреча",
                "message" => "сообщение",
                _ => "разговор",
            };
            s.push_str(&format!("\n- {} {}: {}", i.date, kind, i.note));
        }
        for w in &d.waiting {
            s.push_str(&format!("\n- ждём от него: {}", w.title));
        }
        for m in &d.upcoming {
            s.push_str(&format!("\n- встреча в календаре: {} {}", m.start, m.title));
        }
        let hidden = d.facts.len() - facts.len();
        if hidden > 0 {
            s.push_str(&format!(
                "\n[{hidden} личных фактов скрыто: они передаются только локальной модели]"
            ));
        }
        Some(s)
    }
}

/// The people service.
pub struct People {
    memory: Arc<Memory>,
    store: Store,
    time: Arc<TimeCtx>,
    calendar: Arc<Calendar>,
    /// Weak: threads hold people (tools, composer), so a strong link would be a cycle.
    threads: OnceLock<std::sync::Weak<Threads>>,
    /// Bumped on every change (SSE `people_changed`).
    version: Arc<watch::Sender<u64>>,
    write: tokio::sync::Mutex<()>,
}

/// A deleted person's data in `people_trash` (change people-delete).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Trash {
    entities: Vec<Entity>,
    /// Every version of every erased chain.
    facts: Vec<Fact>,
    /// Interactions with only this person.
    removed: Vec<Interaction>,
    /// Interactions with others too, as they were.
    detached: Vec<Interaction>,
    /// `(task item id, entity id)` of unlinked waiting items.
    waiting: Vec<(String, String)>,
}

/// The JSON schema of a capture answer.
pub fn capture_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "kind": {"type": "string", "enum": ["meeting", "conversation", "message"]},
            "when": {"type": ["string", "null"]},
            "people": {"type": "array", "items": {
                "type": "object",
                "properties": {"name": {"type": "string"}},
                "required": ["name"], "additionalProperties": false
            }},
            "note": {"type": "string"},
            "facts": {"type": "array", "items": {
                "type": "object",
                "properties": {"person": {"type": "integer"}, "text": {"type": "string"}},
                "required": ["person", "text"], "additionalProperties": false
            }}
        },
        "required": ["kind", "when", "people", "note", "facts"],
        "additionalProperties": false
    })
}

/// Instructions of the capture model.
pub const CAPTURE_SYSTEM: &str = "You turn one note of the user about a contact with other people into a record. Return JSON only.\n- kind: meeting (they met in person), conversation (a call or a talk), message (texting, email).\n- when: the time phrase of the note copied verbatim (\"вчера\", \"в прошлый вторник\"), or null when it names none. Never compute a date.\n- people: everyone the user met or talked to, each name as written but in the nominative case (\"встретил Ивана\" -> \"Иван\"). Never invent people; never include the user.\n- note: one short sentence about the contact in the note's language, without the people's names when possible.\n- facts: lasting facts about one of the people (index into people), short, without the name (\"Ищет дизайнера\"). Only what the note says.";

/// A parsed capture answer.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct CaptureAnswer {
    pub kind: String,
    pub when: Option<String>,
    pub people: Vec<CaptureName>,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub facts: Vec<ProposedFact>,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct CaptureName {
    pub name: String,
}

/// Parse the model's answer (a JSON object, maybe inside a code fence).
pub fn parse_capture(answer: &str) -> Result<CaptureAnswer> {
    let t = answer.trim();
    let t = t
        .strip_prefix("```json")
        .or_else(|| t.strip_prefix("```"))
        .map(|x| x.trim_end_matches("```"))
        .unwrap_or(t);
    let start = t.find('{').unwrap_or(0);
    let end = t.rfind('}').map(|i| i + 1).unwrap_or(t.len());
    serde_json::from_str(&t[start..end])
        .map_err(|e| PeopleError::Internal(format!("the capture answer is not valid JSON: {e}")))
}

impl People {
    pub fn new(
        memory: Arc<Memory>,
        store: Store,
        time: Arc<TimeCtx>,
        calendar: Arc<Calendar>,
    ) -> Arc<People> {
        let p = Arc::new(People {
            memory,
            store,
            time,
            calendar,
            threads: OnceLock::new(),
            version: Arc::new(watch::Sender::new(0)),
            write: tokio::sync::Mutex::new(()),
        });
        // waiting items resolve `waiting_on` to a person by exact name (no confirmation)
        // weak: the store must not keep the memory engine (and its lock) alive
        let graph = Arc::downgrade(&p.memory.graph());
        p.store
            .db()
            .set_person_resolver(Box::new(move |name: &str| {
                let dir = Directory::new(graph.upgrade()?.entities().ok()?);
                dir.resolve_exact(name, Some(EntityKind::Person))
                    .one()
                    .map(str::to_string)
            }));
        p
    }

    /// The memory engine (sync reads for tool approvals).
    pub fn memory_graph(&self) -> Arc<dyn lh_memory::MemoryGraph> {
        self.memory.graph()
    }

    pub fn set_threads(&self, t: &Arc<Threads>) {
        let _ = self.threads.set(Arc::downgrade(t));
    }

    /// Follow memory writes (facts change person pages) into `people_changed`.
    pub fn spawn(self: &Arc<Self>) {
        // holds only the counter, never the memory (its store lock must go with the daemon)
        let version = Arc::downgrade(&self.version);
        let mut rx = self.memory.versions();
        tokio::spawn(async move {
            while rx.changed().await.is_ok() {
                let Some(v) = version.upgrade() else { return };
                v.send_modify(|n| *n += 1);
            }
        });
    }

    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.version.subscribe()
    }

    fn bump(&self) {
        self.version.send_modify(|v| *v += 1);
    }

    fn productivity_on(&self) -> bool {
        self.threads
            .get()
            .and_then(std::sync::Weak::upgrade)
            .is_some_and(|t| t.active_modules().allows(crate::inbox::MODULE, None))
    }

    fn now_ts(&self) -> String {
        lh_memory::format_ts(self.time.now().timestamp())
    }

    pub fn today(&self) -> Date {
        self.time.now().date()
    }

    /// Typed entities whose names fact entities use but no entity covers yet (spec: people,
    /// "Migration of entity names"); returns how many were created. Runs once, synchronously,
    /// while the daemon opens (before anything else writes).
    pub fn migrate_now(&self) -> Result<usize> {
        let g = self.memory.graph();
        let facts = g.list(&Filter {
            include_history: true,
            ..Filter::default()
        })?;
        let made = core::migrate_names(&Directory::new(g.entities()?), &facts, &self.now_ts());
        if !made.is_empty() {
            g.put_entities(&made)?;
            tracing::info!(
                entities = made.len(),
                "people: entity names migrated to typed entities"
            );
        }
        Ok(made.len())
    }

    pub async fn directory(&self) -> Result<Directory> {
        Ok(Directory::new(self.memory.read(|g| g.entities()).await?))
    }

    async fn calendar_events(&self, today: Date) -> Vec<CalendarEvent> {
        if !self.productivity_on() {
            return Vec::new();
        }
        let zone = self.time.zone();
        let from = today
            .checked_sub(jiff::Span::new().days(PAST_DAYS))
            .unwrap_or(today);
        let to = today
            .checked_add(jiff::Span::new().days(UPCOMING_DAYS + 1))
            .unwrap_or(today);
        let range = Range::new(day_start(from, &zone), day_start(to, &zone));
        let (s, e) = (range.start.as_microsecond(), range.end.as_microsecond());
        // the cache only: a person page never makes the calendar fetch
        let found = self
            .store
            .call(move |db| {
                let mut out = Vec::new();
                for a in db.calendar_accounts()? {
                    for event in db.cached_events(&a.account.id, s, e)? {
                        out.push(Found {
                            account_id: a.account.id.clone(),
                            event,
                        });
                    }
                }
                Ok(out)
            })
            .await;
        let found = match found {
            Ok(f) => f,
            Err(e) => {
                tracing::warn!("people: calendar cache unreadable: {e}");
                return Vec::new();
            }
        };
        let g = Gathered {
            events: found
                .into_iter()
                .filter(|f| f.event.when.overlaps(&range, &zone))
                .collect(),
            ..Gathered::default()
        };
        match self.calendar.events_view(&range, g).await {
            Ok(mut v) => {
                v.events.sort_by(|a, b| a.start.cmp(&b.start));
                v.events
            }
            Err(e) => {
                tracing::warn!("people: calendar view failed: {e}");
                Vec::new()
            }
        }
    }

    /// Read everything once.
    pub async fn snapshot(&self) -> Result<Snapshot> {
        let today = self.today();
        let (entities, interactions, facts) = self
            .memory
            .read(|g| {
                Ok((
                    g.entities()?,
                    g.interactions()?,
                    g.list(&Filter::default())?,
                ))
            })
            .await?;
        let waiting = if self.productivity_on() {
            self.store.call(|db| db.list_tasks(Some("waiting"))).await?
        } else {
            Vec::new()
        };
        Ok(Snapshot {
            dir: Directory::new(entities),
            interactions,
            facts,
            events: self.calendar_events(today).await,
            waiting,
            today: today.to_string(),
        })
    }

    /// Exactly one root entity for `r` (id, email or name; stems allowed), else an error that
    /// names the candidates.
    pub fn pick(dir: &Directory, r: &str, kind: Option<EntityKind>) -> Result<String> {
        match dir.resolve(r, kind) {
            Resolution::One(id) => Ok(id),
            Resolution::None => Err(PeopleError::NotFound(format!("«{}» not found", r.trim()))),
            Resolution::Many(ids) => Err(PeopleError::Ambiguous(
                format!("«{}» matches several entities", r.trim()),
                ids.iter()
                    .filter_map(|i| dir.get(i))
                    .map(person_ref)
                    .collect(),
            )),
        }
    }

    /// `GET /v1/people`: roots of a kind (`all`: every kind), filtered by a name substring;
    /// persons not contacted for longest first, then by name.
    pub async fn list(&self, kind: Option<&str>, q: Option<&str>) -> Result<PeopleList> {
        let kind = match kind.map(str::trim).filter(|k| !k.is_empty()) {
            None => Some(EntityKind::Person),
            Some("all") => None,
            Some(k) => Some(EntityKind::parse(k).ok_or_else(|| {
                PeopleError::Invalid(format!("unknown kind `{k}` (person, org, topic, all)"))
            })?),
        };
        let snap = self.snapshot().await?;
        let q = q.map(core::fold_name).filter(|q| !q.is_empty());
        let people = snap
            .dir
            .roots(kind)
            .into_iter()
            .filter(|e| {
                q.as_ref().is_none_or(|q| {
                    snap.dir
                        .group_names(&e.id)
                        .iter()
                        .any(|n| core::fold_name(n).contains(q.as_str()))
                })
            })
            .map(|e| snap.summary(e))
            .collect();
        Ok(PeopleList {
            people,
            today: snap.today,
        })
    }

    pub async fn detail(&self, r: &str) -> Result<PersonDetail> {
        let snap = self.snapshot().await?;
        let id = Self::pick(&snap.dir, r, None)?;
        snap.detail(&id)
            .ok_or_else(|| PeopleError::NotFound(format!("«{r}» not found")))
    }

    /// `POST /v1/people/{ref}/prepare` (change people-ux-p1): the next meeting, facts, open
    /// waiting items and the last interactions are picked by code; the chat model only
    /// phrases a short summary and what to discuss. Private persons go only to a local model.
    pub async fn prepare(&self, r: &str) -> Result<PersonPrep> {
        let snap = self.snapshot().await?;
        let id = Self::pick(&snap.dir, r, None)?;
        let d = snap
            .detail(&id)
            .ok_or_else(|| PeopleError::NotFound(format!("«{r}» not found")))?;
        let mut prep = PersonPrep {
            person: d.person.clone(),
            meeting: d.upcoming.first().cloned(),
            facts: d.facts.iter().take(PREP_FACTS).cloned().collect(),
            waiting: d.waiting.clone(),
            recent: d.interactions.iter().take(PREP_RECENT).cloned().collect(),
            summary: None,
            topics: Vec::new(),
            model: None,
            note: None,
        };
        let Some(threads) = self.threads.get().and_then(std::sync::Weak::upgrade) else {
            prep.note = Some("модель недоступна".into());
            return Ok(prep);
        };
        let Some(model) = threads
            .settings()
            .current()
            .default_model
            .or_else(|| crate::memory::extraction_model(&threads))
            .filter(|m| !m.trim().is_empty())
        else {
            prep.note = Some("модель не выбрана — показано то, что известно".into());
            return Ok(prep);
        };
        let local = threads.models().is_local(&model);
        let Some(card) = snap.card_for_model(&id, local) else {
            prep.note = Some(
                "человек личный: сводку пишет только локальная модель — показано то, что известно"
                    .into(),
            );
            return Ok(prep);
        };
        let mut text = card;
        if let Some(m) = &prep.meeting {
            text.push_str(&format!("\nближайшая встреча: {} {}", m.start, m.title));
        }
        let req = ChatRequest {
            model: model.clone(),
            system: Some(format!(
                "{PREP_SYSTEM}\n\n{}",
                threads.time().context_block("").await
            )),
            messages: vec![Message::user(&text)],
            response_schema: Some(prep_schema()),
            ..ChatRequest::default()
        };
        let answer = tokio::time::timeout(
            CAPTURE_TIMEOUT,
            crate::temporal::collect(threads.models().stream(req)),
        )
        .await;
        match answer {
            Ok(Ok(a)) => match parse_prep(&a) {
                Some((summary, topics)) => {
                    prep.summary = Some(summary);
                    prep.topics = topics;
                    prep.model = Some(model);
                }
                None => prep.note = Some("модель ответила не по форме".into()),
            },
            Ok(Err(e)) => {
                tracing::warn!("people prepare: {e}");
                prep.note = Some("модель не ответила — показано то, что известно".into());
            }
            Err(_) => prep.note = Some("модель не ответила вовремя".into()),
        }
        Ok(prep)
    }

    async fn detail_of(&self, id: &str) -> Result<PersonDetail> {
        let snap = self.snapshot().await?;
        let root = snap
            .dir
            .root(id)
            .map(|e| e.id.clone())
            .ok_or_else(|| PeopleError::NotFound(format!("entity {id} not found")))?;
        snap.detail(&root)
            .ok_or_else(|| PeopleError::NotFound(format!("entity {id} not found")))
    }

    async fn put(&self, e: Vec<Entity>) -> Result<()> {
        self.memory
            .people_write(move |g| g.put_entities(&e))
            .await?;
        self.bump();
        Ok(())
    }

    /// `POST /v1/people`.
    pub async fn create(&self, req: NewPerson) -> Result<PersonDetail> {
        let _w = self.write.lock().await;
        let kind = match req.kind.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
            None => EntityKind::Person,
            Some(k) => EntityKind::parse(k).ok_or_else(|| {
                PeopleError::Invalid(format!("unknown kind `{k}` (person, org, topic)"))
            })?,
        };
        let mut e = Entity::new(kind, &req.name, &self.now_ts());
        e.aliases = req.aliases;
        e.emails = req.emails;
        if let Some(p) = req.private {
            e.private = p;
        }
        let e = e.validated()?;
        let id = e.id.clone();
        self.put(vec![e]).await?;
        self.detail_of(&id).await
    }

    async fn entity(&self, id: &str) -> Result<(Directory, Entity)> {
        let dir = self.directory().await?;
        let rid = Self::pick(&dir, id, None)?;
        let e = dir
            .get(&rid)
            .cloned()
            .ok_or_else(|| PeopleError::NotFound(format!("entity {id} not found")))?;
        Ok((dir, e))
    }

    /// `PATCH /v1/people/{id}`: rename (the old name stays as an alias), kind, private.
    pub async fn patch(&self, id: &str, p: PersonPatch) -> Result<PersonDetail> {
        let _w = self.write.lock().await;
        let (dir, mut e) = self.entity(id).await?;
        if let Some(n) = &p.name
            && core::fold_name(n) != core::fold_name(&e.name)
        {
            let old = std::mem::replace(&mut e.name, n.clone());
            e.aliases.push(old);
            e.aliases
                .retain(|a| core::fold_name(a) != core::fold_name(n));
        }
        if let Some(k) = &p.kind {
            e.kind = EntityKind::parse(k).ok_or_else(|| {
                PeopleError::Invalid(format!("unknown kind `{k}` (person, org, topic)"))
            })?;
        }
        let mut changed = vec![];
        if let Some(pv) = p.private {
            // the flag is the person's: every merged entity follows
            for m in dir.group(&e.id).into_iter().skip(1) {
                let mut m = m.clone();
                m.private = pv;
                m.updated_at = self.now_ts();
                changed.push(m);
            }
            e.private = pv;
        }
        e.updated_at = self.now_ts();
        let id = e.id.clone();
        changed.push(e.validated()?);
        self.put(changed).await?;
        if p.private.is_some() {
            self.sync_interaction_privacy().await?;
        }
        self.detail_of(&id).await
    }

    /// An interaction is private while any of its people is (after a person's flag changed).
    async fn sync_interaction_privacy(&self) -> Result<()> {
        self.memory
            .people_write(|g| {
                let dir = Directory::new(g.entities()?);
                let changed: Vec<Interaction> = g
                    .interactions()?
                    .into_iter()
                    .filter_map(|mut i| {
                        let p = i
                            .people
                            .iter()
                            .any(|x| dir.root(x).is_some_and(|r| dir.group_private(&r.id)));
                        (p != i.private).then(|| {
                            i.private = p;
                            i
                        })
                    })
                    .collect();
                if !changed.is_empty() {
                    g.put_interactions(&changed)?;
                }
                Ok(())
            })
            .await?;
        Ok(())
    }

    /// `POST /v1/people/{id}/aliases`.
    pub async fn aliases(&self, id: &str, c: AliasChange) -> Result<PersonDetail> {
        let _w = self.write.lock().await;
        let (dir, mut e) = self.entity(id).await?;
        let gone: BTreeSet<String> = c.remove.iter().map(|a| core::fold_name(a)).collect();
        let mut changed = Vec::new();
        // a removed alias may live on a merged entity
        for m in dir.group(&e.id).into_iter().skip(1) {
            if m.aliases.iter().any(|a| gone.contains(&core::fold_name(a))) {
                let mut m = m.clone();
                m.aliases.retain(|a| !gone.contains(&core::fold_name(a)));
                m.updated_at = self.now_ts();
                changed.push(m);
            }
        }
        e.aliases.retain(|a| !gone.contains(&core::fold_name(a)));
        e.aliases.extend(c.add.iter().cloned());
        let gone_mail: BTreeSet<String> = c
            .remove_emails
            .iter()
            .map(|m| m.trim().to_lowercase())
            .collect();
        e.emails.retain(|m| !gone_mail.contains(m));
        e.emails.extend(c.add_emails.iter().cloned());
        e.updated_at = self.now_ts();
        let id = e.id.clone();
        changed.push(e.validated()?);
        self.put(changed).await?;
        self.detail_of(&id).await
    }

    /// `POST /v1/people/{id}/merge`.
    pub async fn merge(&self, id: &str, from: &str) -> Result<PersonDetail> {
        let _w = self.write.lock().await;
        let dir = self.directory().await?;
        let target = Self::pick(&dir, id, None)?;
        let source = Self::pick(&dir, from, None)?;
        let mut m = core::merge(&dir, &target, &source, &self.now_ts())?;
        let mut changed = Vec::new();
        if m.private && !dir.get(&target).is_some_and(|t| t.private) {
            // the merged person is private when either part was
            let mut t = dir.get(&target).cloned().expect("target");
            t.private = true;
            changed.push(t);
        }
        m.updated_at = self.now_ts();
        changed.push(m);
        self.put(changed).await?;
        self.sync_interaction_privacy().await?;
        self.detail_of(&target).await
    }

    /// `POST /v1/people/{id}/split`: `{id}` is the merged entity.
    pub async fn split(&self, id: &str) -> Result<PersonDetail> {
        let _w = self.write.lock().await;
        let dir = self.directory().await?;
        let key = id.trim();
        let e = if dir.get(key).is_some() {
            key.to_string()
        } else {
            // by name: the merged entity that carries it
            let f = core::fold_name(key);
            dir.all()
                .find(|e| {
                    e.merged_into.is_some() && e.names().iter().any(|n| core::fold_name(n) == f)
                })
                .map(|e| e.id.clone())
                .ok_or_else(|| PeopleError::NotFound(format!("no merged entity «{key}»")))?
        };
        let s = core::split(&dir, &e, &self.now_ts())?;
        let id = s.id.clone();
        self.put(vec![s]).await?;
        self.detail_of(&id).await
    }

    /// The entity keys of a new fact about `root`: its id and its folded name.
    fn fact_entities(e: &Entity) -> Vec<String> {
        vec![e.id.clone(), core::fold_name(&e.name)]
    }

    /// `POST /v1/people/{id}/notes`: a fact about the person, private unless asked.
    pub async fn note(
        &self,
        id: &str,
        text: &str,
        private: Option<bool>,
        source: Source,
    ) -> Result<MemoryFact> {
        let (_, e) = self.entity(id).await?;
        let f = NewFact {
            text: text.to_string(),
            kind: if e.kind == EntityKind::Person {
                Kind::Person
            } else {
                Kind::Fact
            },
            entities: Self::fact_entities(&e),
            source,
            confidence: 1.0,
            private: private.unwrap_or(e.kind == EntityKind::Person || e.private),
            pinned: false,
            scope: lh_memory::USER_SCOPE.into(),
        };
        let f = self.memory.add(f).await?;
        self.bump();
        Ok(crate::memory::wire(f))
    }

    /// A date `YYYY-MM-DD` from a date or a phrase (computed by code), else today.
    pub async fn date_of(&self, date: Option<&str>, when: Option<&str>) -> Result<String> {
        let input = date.or(when).map(str::trim).filter(|s| !s.is_empty());
        let Some(input) = input else {
            return Ok(self.today().to_string());
        };
        let prefs = self.time.prefs().await;
        let d = crate::clarify::edit_due(input, &self.time.now(), &prefs)
            .map_err(|e| PeopleError::Invalid(e.to_string()))?;
        match d.value {
            Some(v) if v.len() >= 10 => Ok(v[..10].to_string()),
            _ => Err(PeopleError::Invalid(format!(
                "«{input}» is not one date{}",
                d.question.map(|q| format!(": {q}")).unwrap_or_default()
            ))),
        }
    }

    /// `POST /v1/people/interactions`.
    /// Dates (`YYYY-MM-DD`) of interactions dated `from..=to`, for the flows (change
    /// add-reflection-sankey): only counted there, never named.
    pub async fn interaction_dates(&self, from: &str, to: &str) -> Result<Vec<String>> {
        let (f, t) = (from.to_string(), to.to_string());
        Ok(self
            .memory
            .read(move |g| {
                Ok(g.interactions()?
                    .into_iter()
                    .filter(|i| i.date.as_str() >= f.as_str() && i.date.as_str() <= t.as_str())
                    .map(|i| i.date)
                    .collect())
            })
            .await?)
    }

    pub async fn add_interaction(&self, req: NewInteraction) -> Result<InteractionView> {
        let _w = self.write.lock().await;
        let dir = self.directory().await?;
        let mut people = Vec::new();
        for p in &req.people {
            people.push(Self::pick(&dir, p, None)?);
        }
        let kind = match req.kind.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
            None => InteractionKind::Conversation,
            Some(k) => InteractionKind::parse(k).ok_or_else(|| {
                PeopleError::Invalid(format!(
                    "unknown kind `{k}` (meeting, conversation, message)"
                ))
            })?,
        };
        let date = self
            .date_of(req.date.as_deref(), req.when.as_deref())
            .await?;
        let private = people.iter().any(|p| dir.group_private(p));
        let i = Interaction {
            id: lh_memory::new_id(),
            kind,
            date,
            people,
            note: req.note.clone(),
            source: req
                .source
                .as_ref()
                .map(core_source)
                .unwrap_or(core::InteractionSource::Manual),
            private,
            recorded_at: self.now_ts(),
        }
        .validated()?;
        let v = interaction_view(&dir, &i);
        self.memory
            .people_write(move |g| g.put_interactions(&[i]))
            .await?;
        self.bump();
        Ok(v)
    }

    pub async fn delete_interaction(&self, id: &str) -> Result<()> {
        let _w = self.write.lock().await;
        let key = id.to_string();
        let found = self
            .memory
            .people_write(move |g| {
                let found = g.interactions()?.iter().any(|i| i.id == key);
                if found {
                    g.delete_interactions(&[key])?;
                }
                Ok(found)
            })
            .await?;
        if !found {
            return Err(PeopleError::NotFound(format!("interaction {id} not found")));
        }
        self.bump();
        Ok(())
    }

    /// `GET /v1/people/meetings` (change today-meeting-prep): the meetings of `date` (default
    /// today) with known persons among the attendees, in start order.
    pub async fn meetings_of_day(&self, date: Option<&str>) -> Result<DayMeetings> {
        let date = match date.map(str::trim).filter(|d| !d.is_empty()) {
            Some(d) => d
                .parse::<Date>()
                .map_err(|_| PeopleError::Invalid(format!("date `{d}` is not YYYY-MM-DD")))?
                .to_string(),
            None => self.today().to_string(),
        };
        let snap = self.snapshot().await?;
        let persons = snap.dir.roots(Some(EntityKind::Person));
        let mut meetings = Vec::new();
        for e in snap
            .events
            .iter()
            .filter(|e| e.status != "cancelled" && event_date(e) == date)
        {
            let people: Vec<PersonRef> = persons
                .iter()
                .filter(|p| snap.attends(&p.id, e))
                .map(|p| PersonRef {
                    id: p.id.clone(),
                    name: p.name.clone(),
                })
                .collect();
            if !people.is_empty() {
                meetings.push(MeetingPeople {
                    calendar_id: e.calendar_id.clone(),
                    uid: e.uid.clone(),
                    instance: e.instance.clone(),
                    title: e.title.clone(),
                    start: e.start.clone(),
                    people,
                });
            }
        }
        Ok(DayMeetings { date, meetings })
    }

    /// `DELETE /v1/people/{ref}` (change people-delete). The person and every entity merged
    /// into it leave people, memory and model context at once: facts about them are erased
    /// (every version, any scope), memory suggestions about them rejected, interactions with
    /// only them removed, interactions with other people kept without them, waiting items
    /// unlinked (the items stay). Unless `now`, the data waits in the local trash for
    /// [`KEEP_DELETED_DAYS`] for [`People::restore`].
    pub async fn delete(&self, r: &str, now: bool) -> Result<PersonDeleted> {
        let _w = self.write.lock().await;
        let dir = self.directory().await?;
        let picked = Self::pick(&dir, r, None)?;
        let root = dir
            .root(&picked)
            .cloned()
            .ok_or_else(|| PeopleError::NotFound(format!("entity {r} not found")))?;
        let entities: Vec<Entity> = dir.group(&root.id).into_iter().cloned().collect();
        let ids: Vec<String> = entities.iter().map(|e| e.id.clone()).collect();
        let group: BTreeSet<String> = ids.iter().cloned().collect();

        // facts: every chain with a version about the person
        let all = self
            .memory
            .list(Filter {
                include_history: true,
                ..Filter::default()
            })
            .await?;
        let mut chains: Vec<Vec<Fact>> = Vec::new();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for f in all.iter().filter(|f| dir.fact_is_about(&root.id, f)) {
            if seen.contains(&f.id) {
                continue;
            }
            let chain = self.memory.history(&f.id).await?;
            seen.extend(chain.iter().map(|c| c.id.clone()));
            chains.push(chain);
        }

        // interactions
        let (_, all_i) = self.memory.people_all().await?;
        let mut removed = Vec::new();
        let mut detached = Vec::new();
        let mut kept = Vec::new();
        for i in dir.interactions_of(&root.id, &all_i) {
            let rest: Vec<String> = i
                .people
                .iter()
                .filter(|p| !group.contains(*p))
                .cloned()
                .collect();
            if rest.is_empty() {
                removed.push(i.clone());
            } else {
                detached.push(i.clone());
                kept.push(Interaction {
                    people: rest,
                    ..i.clone()
                });
            }
        }

        // the trash first: a failure below leaves something to restore
        let waiting_ids = ids.clone();
        let waiting = self
            .store
            .call(move |db| db.unlink_waiting_person(&waiting_ids))
            .await?;
        let trash = Trash {
            entities: entities.clone(),
            facts: chains.iter().flatten().cloned().collect(),
            removed: removed.clone(),
            detached: detached.clone(),
            waiting,
        };
        let (deleted_at, restore_until) = if now {
            (self.now_ts(), None)
        } else {
            let body = serde_json::to_string(&trash)
                .map_err(|e| PeopleError::Internal(format!("people trash: {e}")))?;
            let (id, name) = (root.id.clone(), root.name.clone());
            let (us, at) = self
                .store
                .call(move |db| db.insert_people_trash(&id, &name, &body))
                .await?;
            (
                at,
                Some(crate::store::format_ts(us + KEEP_DELETED_DAYS * DAY_US)),
            )
        };

        for chain in &chains {
            if let Some(f) = chain.first() {
                match self.memory.erase(&f.id).await {
                    Ok(()) | Err(MemoryError::NotFound(_)) => {}
                    Err(e) => return Err(e.into()),
                }
            }
        }
        let candidates = self.memory.candidates().await.unwrap_or_default();
        for c in candidates.iter().filter(|c| {
            c.entities.iter().any(|e| {
                group.contains(e) || dir.resolve_exact(e, None).one() == Some(root.id.as_str())
            })
        }) {
            let _ = self.memory.reject(&c.id).await;
        }
        let gone: Vec<String> = removed.iter().map(|i| i.id.clone()).collect();
        let del_ids = ids.clone();
        self.memory
            .people_write(move |g| {
                g.delete_interactions(&gone)?;
                g.put_interactions(&kept)?;
                g.delete_entities(&del_ids)
            })
            .await?;
        self.bump();
        tracing::info!(
            facts = chains.len(),
            interactions_removed = removed.len(),
            interactions_detached = detached.len(),
            restorable = !now,
            "people: person deleted"
        );
        Ok(PersonDeleted {
            id: root.id.clone(),
            name: root.name.clone(),
            deleted_at,
            restore_until,
            facts: chains.len(),
            interactions_removed: removed.len(),
            interactions_detached: detached.len(),
        })
    }

    /// `POST /v1/people/{id}/restore`: undo a delete within the window (404 after it, after a
    /// delete with `now`, or after a restore).
    pub async fn restore(&self, id: &str) -> Result<PersonDetail> {
        let _w = self.write.lock().await;
        let key = id.trim().to_string();
        let k2 = key.clone();
        let row = self.store.call(move |db| db.take_people_trash(&k2)).await?;
        let gone = || PeopleError::NotFound(format!("no deleted person {key} to restore"));
        let Some((body, deleted_us)) = row else {
            return Err(gone());
        };
        if self.store.db().clock_us() - deleted_us > KEEP_DELETED_DAYS * DAY_US {
            return Err(gone());
        }
        let t: Trash = serde_json::from_str(&body)
            .map_err(|e| PeopleError::Internal(format!("people trash: {e}")))?;
        let Trash {
            entities,
            facts,
            removed,
            detached,
            waiting,
        } = t;
        self.memory
            .people_write(move |g| {
                g.put_entities(&entities)?;
                g.put_interactions(&removed)?;
                // detached ones get their people back if they still exist
                let now: std::collections::HashMap<String, Interaction> = g
                    .interactions()?
                    .into_iter()
                    .map(|i| (i.id.clone(), i))
                    .collect();
                let back: Vec<Interaction> = detached
                    .into_iter()
                    .filter_map(|orig| {
                        let cur = now.get(&orig.id)?;
                        let mut people = orig.people.clone();
                        for p in &cur.people {
                            if !people.contains(p) {
                                people.push(p.clone());
                            }
                        }
                        Some(Interaction {
                            people,
                            ..cur.clone()
                        })
                    })
                    .collect();
                g.put_interactions(&back)
            })
            .await?;
        self.memory.import_missing(facts).await?;
        self.store
            .call(move |db| db.relink_waiting_person(&waiting))
            .await?;
        self.bump();
        self.detail_of(&key).await
    }

    /// `GET /v1/people/deleted`: what can still be restored, newest first.
    pub async fn deleted(&self) -> Result<DeletedPeople> {
        let rows = self.store.call(|db| db.people_trash()).await?;
        let now = self.store.db().clock_us();
        Ok(DeletedPeople {
            people: rows
                .into_iter()
                .filter(|(_, _, us, _)| now - us <= KEEP_DELETED_DAYS * DAY_US)
                .map(|(id, name, us, at)| DeletedPerson {
                    id,
                    name,
                    deleted_at: at,
                    restore_until: crate::store::format_ts(us + KEEP_DELETED_DAYS * DAY_US),
                })
                .collect(),
        })
    }

    /// Drop trash entries past [`KEEP_DELETED_DAYS`]; how many.
    pub async fn purge_deleted(&self) -> Result<usize> {
        let ids = self
            .store
            .call(|db| db.purge_people_trash(KEEP_DELETED_DAYS * DAY_US))
            .await?;
        if !ids.is_empty() {
            tracing::info!("people: purged {} deleted person(s)", ids.len());
        }
        Ok(ids.len())
    }

    /// `GET /v1/people/resolve`.
    pub async fn resolve(&self, name: &str, kind: Option<&str>) -> Result<Resolved> {
        let kind = kind
            .filter(|k| !k.trim().is_empty())
            .map(|k| {
                EntityKind::parse(k)
                    .ok_or_else(|| PeopleError::Invalid(format!("unknown kind `{k}`")))
            })
            .transpose()?;
        let dir = self.directory().await?;
        let refs = |ids: &[String]| {
            ids.iter()
                .filter_map(|i| dir.get(i))
                .map(person_ref)
                .collect()
        };
        Ok(match dir.resolve(name, kind) {
            Resolution::None => Resolved {
                status: "none".into(),
                candidates: vec![],
            },
            Resolution::One(id) => Resolved {
                status: "one".into(),
                candidates: refs(&[id]),
            },
            Resolution::Many(ids) => Resolved {
                status: "many".into(),
                candidates: refs(&ids),
            },
        })
    }

    /// Turn a parsed capture answer into a proposal (dates and names resolved by code).
    pub async fn proposal_from(
        &self,
        text: &str,
        a: CaptureAnswer,
        source: InteractionSource,
        model: &str,
    ) -> Result<PeopleProposal> {
        let dir = self.directory().await?;
        let mut warnings = Vec::new();
        let kind = InteractionKind::parse(&a.kind)
            .unwrap_or(InteractionKind::Conversation)
            .as_str()
            .to_string();
        let when = a.when.filter(|w| !w.trim().is_empty());
        let date = match self.date_of(None, when.as_deref()).await {
            Ok(d) => d,
            Err(e) => {
                warnings.push(format!("дата не определена ({e}); стоит сегодняшняя"));
                self.today().to_string()
            }
        };
        if date > self.today().to_string() {
            warnings.push(format!("дата {date} в будущем"));
        }
        let mut people: Vec<ProposedPerson> = Vec::new();
        for n in a.people {
            let name = n.name.split_whitespace().collect::<Vec<_>>().join(" ");
            if name.is_empty()
                || people
                    .iter()
                    .any(|p| core::fold_name(&p.name) == core::fold_name(&name))
            {
                continue;
            }
            let (id, candidates) = match dir.resolve(&name, Some(EntityKind::Person)) {
                Resolution::One(id) => (Some(id), vec![]),
                Resolution::None => (None, vec![]),
                Resolution::Many(ids) => (
                    None,
                    ids.iter()
                        .filter_map(|i| dir.get(i))
                        .map(person_ref)
                        .collect(),
                ),
            };
            people.push(ProposedPerson {
                name,
                id,
                candidates,
            });
        }
        if people.is_empty() {
            return Err(PeopleError::Invalid(
                "no person found in the text; name who you met or talked to".into(),
            ));
        }
        let facts = a
            .facts
            .into_iter()
            .filter(|f| f.person < people.len() && !f.text.trim().is_empty())
            .collect();
        Ok(PeopleProposal {
            id: lh_memory::new_id(),
            text: text.to_string(),
            kind,
            date,
            when,
            people,
            note: a.note.trim().to_string(),
            facts,
            source,
            model: model.to_string(),
            created_at: self.now_ts(),
            warnings,
        })
    }

    /// `POST /v1/people/capture`: the capture model proposes; nothing is stored but the
    /// proposal (spec: people, "Capture by phrase").
    pub async fn capture(
        &self,
        text: &str,
        source: Option<InteractionSource>,
    ) -> Result<PeopleProposal> {
        let text = text.trim();
        if text.is_empty() {
            return Err(PeopleError::Invalid("`text` must not be empty".into()));
        }
        if text.chars().count() > MAX_CAPTURE_CHARS {
            return Err(PeopleError::Invalid(format!(
                "`text` is longer than {MAX_CAPTURE_CHARS} characters"
            )));
        }
        let threads = self
            .threads
            .get()
            .and_then(std::sync::Weak::upgrade)
            .ok_or_else(|| PeopleError::Internal("capture is not ready yet".into()))?;
        let model = crate::memory::extraction_model(&threads)
            .or_else(|| threads.settings().current().default_model)
            .filter(|m| !m.trim().is_empty())
            .ok_or_else(|| {
                PeopleError::Invalid(
                    "no model for capture (set default_model or memory.extract_model); add the interaction by hand instead".into(),
                )
            })?;
        let req = ChatRequest {
            model: model.clone(),
            system: Some(format!(
                "{CAPTURE_SYSTEM}\n\n{}",
                threads.time().context_block("").await
            )),
            messages: vec![Message::user(text)],
            response_schema: Some(capture_schema()),
            ..ChatRequest::default()
        };
        let answer = tokio::time::timeout(
            CAPTURE_TIMEOUT,
            crate::temporal::collect(threads.models().stream(req)),
        )
        .await
        .map_err(|_| PeopleError::Internal(format!("no answer from {model}")))?
        .map_err(PeopleError::Internal)?;
        let parsed = parse_capture(&answer)?;
        let p = self
            .proposal_from(
                text,
                parsed,
                source.unwrap_or(InteractionSource::Manual),
                &model,
            )
            .await?;
        let stored = p.clone();
        self.store
            .call(move |db| db.insert_people_proposal(&stored))
            .await?;
        self.bump();
        Ok(p)
    }

    pub async fn proposals(&self) -> Result<Vec<PeopleProposal>> {
        Ok(self.store.call(|db| db.people_proposals()).await?)
    }

    pub async fn reject(&self, id: &str) -> Result<()> {
        let key = id.to_string();
        if !self
            .store
            .call(move |db| db.delete_people_proposal(&key))
            .await?
        {
            return Err(PeopleError::NotFound(format!("proposal {id} not found")));
        }
        self.bump();
        Ok(())
    }

    /// `POST /v1/people/proposals/{id}/accept`: creates new persons (private), the
    /// interaction and the facts, then removes the proposal.
    pub async fn accept(&self, id: &str, edit: AcceptProposal) -> Result<ProposalAccepted> {
        let key = id.to_string();
        let p = self
            .store
            .call(move |db| db.people_proposal(&key))
            .await?
            .ok_or_else(|| PeopleError::NotFound(format!("proposal {id} not found")))?;
        let choices: Vec<(Option<String>, String)> = match &edit.people {
            Some(c) => {
                if c.len() != p.people.len() {
                    return Err(PeopleError::Invalid(format!(
                        "`people` needs one choice per proposed person ({})",
                        p.people.len()
                    )));
                }
                c.iter().map(|c| (c.id.clone(), c.name.clone())).collect()
            }
            None => {
                if let Some(a) = p.people.iter().find(|x| !x.candidates.is_empty()) {
                    return Err(PeopleError::Ambiguous(
                        format!("«{}» matches several people; choose one", a.name),
                        a.candidates.clone(),
                    ));
                }
                p.people
                    .iter()
                    .map(|x| (x.id.clone(), x.name.clone()))
                    .collect()
            }
        };
        let date = match &edit.date {
            Some(d) => self.date_of(Some(d), None).await?,
            None => p.date.clone(),
        };
        let kind = edit.kind.clone().unwrap_or(p.kind.clone());
        let note = edit.note.clone().unwrap_or(p.note.clone());
        let facts = edit.facts.clone().unwrap_or(p.facts.clone());
        let _w = self.write.lock().await;
        let dir = self.directory().await?;
        let now = self.now_ts();
        let mut ids = Vec::new();
        let mut created = Vec::new();
        let mut new_entities = Vec::new();
        for (cid, name) in &choices {
            match cid {
                Some(cid) => {
                    let root = dir
                        .root(cid)
                        .ok_or_else(|| PeopleError::NotFound(format!("entity {cid} not found")))?;
                    ids.push(root.clone());
                }
                None => {
                    let e = Entity::new(EntityKind::Person, name, &now).validated()?;
                    created.push(person_ref(&e));
                    ids.push(e.clone());
                    new_entities.push(e);
                }
            }
        }
        let private = ids.iter().any(|e| e.private || dir.group_private(&e.id));
        let source = core_source(&p.source);
        let i = Interaction {
            id: lh_memory::new_id(),
            kind: InteractionKind::parse(&kind).ok_or_else(|| {
                PeopleError::Invalid(format!(
                    "unknown kind `{kind}` (meeting, conversation, message)"
                ))
            })?,
            date,
            people: ids.iter().map(|e| e.id.clone()).collect(),
            note,
            source: source.clone(),
            private,
            recorded_at: now,
        }
        .validated()?;
        let mut all = dir.all().cloned().collect::<Vec<_>>();
        all.extend(new_entities.iter().cloned());
        let view_dir = Directory::new(all);
        let view = interaction_view(&view_dir, &i);
        let ins = i.clone();
        self.memory
            .people_write(move |g| {
                if !new_entities.is_empty() {
                    g.put_entities(&new_entities)?;
                }
                g.put_interactions(&[ins])
            })
            .await?;
        let fact_source = match &p.source {
            InteractionSource::Chat { thread_id, seq } => Source::Thread {
                thread_id: thread_id.clone(),
                seq: *seq,
            },
            _ => Source::Manual,
        };
        let mut stored = Vec::new();
        for f in facts {
            let Some(e) = ids.get(f.person) else { continue };
            let nf = NewFact {
                text: f.text.clone(),
                kind: Kind::Person,
                entities: Self::fact_entities(e),
                source: fact_source.clone(),
                confidence: 1.0,
                private: true,
                pinned: false,
                scope: lh_memory::USER_SCOPE.into(),
            };
            stored.push(crate::memory::wire(self.memory.add(nf).await?));
        }
        let key = id.to_string();
        self.store
            .call(move |db| db.delete_people_proposal(&key))
            .await?;
        self.bump();
        Ok(ProposalAccepted {
            interaction: view,
            created,
            facts: stored,
        })
    }

    /// Persons with open waiting items, for the brief and the weekly review (productivity
    /// module on): `(name, open waiting count)`, most first.
    pub async fn waiting_people(&self) -> Vec<(String, usize)> {
        if !self.productivity_on() {
            return Vec::new();
        }
        let Ok(snap) = self.snapshot().await else {
            return Vec::new();
        };
        let mut v: Vec<(String, usize)> = snap
            .dir
            .roots(Some(EntityKind::Person))
            .into_iter()
            .map(|e| (e.name.clone(), snap.waiting_of(&e.id).len()))
            .filter(|(_, n)| *n > 0)
            .collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v
    }
}

/// Purge the people trash past [`KEEP_DELETED_DAYS`] on the threads' schedule
/// ([`crate::threads::PURGE_FIRST_AFTER`], then every [`crate::threads::PURGE_EVERY`]).
pub fn spawn_purge(people: &Arc<People>) {
    let weak = Arc::downgrade(people);
    tokio::spawn(async move {
        tokio::time::sleep(crate::threads::PURGE_FIRST_AFTER).await;
        loop {
            let Some(p) = weak.upgrade() else { return };
            if let Err(e) = p.purge_deleted().await {
                tracing::warn!("purging deleted people failed: {e}");
            }
            drop(p);
            tokio::time::sleep(crate::threads::PURGE_EVERY).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_answer_parses_with_fence() {
        let a = parse_capture(
            "```json\n{\"kind\":\"meeting\",\"when\":null,\"people\":[{\"name\":\"Иван\"}],\"note\":\"на митапе\",\"facts\":[{\"person\":0,\"text\":\"Ищет дизайнера\"}]}\n```",
        )
        .unwrap();
        assert_eq!(a.people[0].name, "Иван");
        assert_eq!(a.facts[0].text, "Ищет дизайнера");
        assert!(parse_capture("нет").is_err());
    }
}
