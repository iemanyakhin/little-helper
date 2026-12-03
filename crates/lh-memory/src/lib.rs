//! Long-term memory of Little Helper (specs: memory-graph-store, memory-facts, memory-review).
//!
//! - [`Fact`], [`NewFact`], [`Filter`]: the fact model (bitemporal, with source and history).
//! - [`MemoryGraph`]: the one storage contract; [`sqlite::SqliteGraph`] here, the Relate engine
//!   in `lh-memory-relate`. Both pass the shared suite in `contract` (feature `contract`).
//! - [`similarity`]: duplicate/conflict heuristics without embeddings.
//! - [`extract`]: the extraction prompt, schema and candidate post-processing.
//! - [`lock`]: the single-owner lock of a store.
//! - [`search`]: hybrid fact search (tantivy full text + entity neighborhood, RRF).
//! - [`context`]: the memory block of a model call within a token budget.
//! - [`export`]: the deterministic backup export and its parser (spec: git-backup).

pub mod context;
pub mod export;
pub mod extract;
pub mod lock;
pub mod people;
pub mod search;
pub mod similarity;
pub mod sqlite;

#[cfg(any(test, feature = "contract"))]
pub mod contract;

use serde::{Deserialize, Serialize};

/// Longest fact text in characters.
pub const MAX_TEXT_CHARS: usize = 500;

/// The user's own scope (seen everywhere). Projects have `project:<id>` (spec: project-memory).
pub const USER_SCOPE: &str = "user";

/// Whether `s` is a scope: `user` or `project:<id>` (id of `[A-Za-z0-9_-]`, at most 64).
pub fn valid_scope(s: &str) -> bool {
    s == USER_SCOPE
        || s.strip_prefix("project:").is_some_and(|id| {
            !id.is_empty()
                && id.len() <= 64
                && id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
}

/// What a fact is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Preference,
    Fact,
    Person,
    Rule,
    Other,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Preference,
        Kind::Fact,
        Kind::Person,
        Kind::Rule,
        Kind::Other,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Preference => "preference",
            Kind::Fact => "fact",
            Kind::Person => "person",
            Kind::Rule => "rule",
            Kind::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.as_str() == s)
    }
}

/// Where a fact came from: a thread event, or the user directly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Source {
    Manual,
    Thread { thread_id: String, seq: u64 },
}

/// A stored fact. Times are RFC 3339 UTC with microseconds (they sort like instants).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    /// Time-ordered id (UUID v7).
    pub id: String,
    pub text: String,
    pub kind: Kind,
    /// Linked entity names (normalized: trimmed, lowercase, sorted).
    pub entities: Vec<String>,
    pub scope: String,
    pub valid_from: String,
    /// Empty while the fact is current.
    pub valid_to: Option<String>,
    pub recorded_at: String,
    pub source: Source,
    pub confidence: f64,
    pub private: bool,
    pub pinned: bool,
    /// The fact this one replaced.
    pub supersedes: Option<String>,
    /// The fact that replaced this one.
    pub superseded_by: Option<String>,
}

impl Fact {
    pub fn is_current(&self) -> bool {
        self.valid_to.is_none()
    }

    /// Whether the fact was valid at `t` (RFC 3339 in the stored format).
    pub fn valid_at(&self, t: &str) -> bool {
        self.valid_from.as_str() <= t && self.valid_to.as_deref().is_none_or(|to| to > t)
    }
}

/// A fact to store.
#[derive(Debug, Clone, PartialEq)]
pub struct NewFact {
    pub text: String,
    pub kind: Kind,
    pub entities: Vec<String>,
    pub source: Source,
    pub confidence: f64,
    pub private: bool,
    pub pinned: bool,
    /// [`USER_SCOPE`] or `project:<id>`. An edit (supersede) keeps the old fact's scope.
    pub scope: String,
}

impl NewFact {
    /// A manual fact: source `manual`, confidence 1.
    pub fn manual(text: &str, kind: Kind) -> NewFact {
        NewFact {
            text: text.to_string(),
            kind,
            entities: Vec::new(),
            source: Source::Manual,
            confidence: 1.0,
            private: false,
            pinned: false,
            scope: USER_SCOPE.into(),
        }
    }

    /// The same fact in another scope.
    pub fn in_scope(mut self, scope: &str) -> NewFact {
        self.scope = scope.to_string();
        self
    }

    pub fn with_entities(mut self, e: &[&str]) -> NewFact {
        self.entities = e.iter().map(|s| s.to_string()).collect();
        self
    }

    /// Check and normalize: text trimmed and non-empty (≤ [`MAX_TEXT_CHARS`]), confidence in
    /// 0..=1, entities trimmed, lowercased, de-duplicated, sorted.
    pub fn validated(mut self) -> Result<NewFact> {
        self.text = self.text.trim().to_string();
        if self.text.is_empty() {
            return Err(Error::Invalid("fact text must not be empty".into()));
        }
        let n = self.text.chars().count();
        if n > MAX_TEXT_CHARS {
            return Err(Error::Invalid(format!(
                "fact text has {n} characters; the limit is {MAX_TEXT_CHARS}"
            )));
        }
        if !(0.0..=1.0).contains(&self.confidence) {
            return Err(Error::Invalid("confidence must be between 0 and 1".into()));
        }
        if !valid_scope(&self.scope) {
            return Err(Error::Invalid(format!(
                "scope must be `user` or `project:<id>`, not `{}`",
                self.scope
            )));
        }
        self.entities = normalize_entities(&self.entities);
        Ok(self)
    }

    /// The stored form of this fact, valid from `now`.
    pub fn into_fact(self, id: String, now: &str) -> Fact {
        Fact {
            id,
            text: self.text,
            kind: self.kind,
            entities: self.entities,
            scope: self.scope,
            valid_from: now.into(),
            valid_to: None,
            recorded_at: now.into(),
            source: self.source,
            confidence: self.confidence,
            private: self.private,
            pinned: self.pinned,
            supersedes: None,
            superseded_by: None,
        }
    }
}

/// Entity names as stored: trimmed, lowercase, unique, sorted.
pub fn normalize_entities(e: &[String]) -> Vec<String> {
    let mut v: Vec<String> = e
        .iter()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Which facts `list` returns.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Filter {
    pub kind: Option<Kind>,
    /// Case-insensitive substring of the text (ё = е).
    pub text: Option<String>,
    /// Also return facts that are no longer current.
    pub include_history: bool,
    /// Facts valid at this instant (stored RFC 3339 format) instead of the current ones.
    pub as_of: Option<String>,
    /// Only facts linked to this entity.
    pub entity: Option<String>,
    /// Only facts in one of these scopes (`None`: every scope).
    pub scopes: Option<Vec<String>>,
}

/// Folding used for text search: lowercase, ё → е.
pub fn fold(s: &str) -> String {
    s.to_lowercase().replace('ё', "е")
}

impl Filter {
    /// Whether `f` passes this filter (shared by every engine, so they behave the same).
    pub fn matches(&self, f: &Fact) -> bool {
        if let Some(t) = &self.as_of {
            if !f.valid_at(t) {
                return false;
            }
        } else if !self.include_history && !f.is_current() {
            return false;
        }
        if self.kind.is_some_and(|k| k != f.kind) {
            return false;
        }
        if let Some(q) = &self.text
            && !fold(&f.text).contains(&fold(q.trim()))
        {
            return false;
        }
        if let Some(e) = &self.entity
            && !f.entities.contains(&e.trim().to_lowercase())
        {
            return false;
        }
        if let Some(s) = &self.scopes
            && !s.contains(&f.scope)
        {
            return false;
        }
        true
    }

    /// Apply this filter and the standard order (newest first).
    pub fn apply(&self, facts: Vec<Fact>) -> Vec<Fact> {
        let mut v: Vec<Fact> = facts.into_iter().filter(|f| self.matches(f)).collect();
        sort_newest_first(&mut v);
        v
    }
}

/// Newest `valid_from` first, ties by id.
pub fn sort_newest_first(v: &mut [Fact]) {
    v.sort_by(|a, b| {
        b.valid_from
            .cmp(&a.valid_from)
            .then_with(|| b.id.cmp(&a.id))
    });
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("fact {0} not found")]
    NotFound(String),
    #[error("{0}")]
    Invalid(String),
    /// An entity or interaction that does not exist (the message names it).
    #[error("{0}")]
    Missing(String),
    #[error("fact {0} is not current (it was already replaced or forgotten)")]
    NotCurrent(String),
    #[error(
        "memory store {path} is locked by another process ({detail}); only lhd may open it — stop the other process or daemon first"
    )]
    Locked { path: String, detail: String },
    #[error("memory store error: {0}")]
    Store(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// The storage contract (spec: memory-graph-store, "Storage contract"). `now` is given by the
/// caller (the daemon's clock), never read by the engine.
pub trait MemoryGraph: Send + Sync {
    /// Engine name (`relate`, `sqlite`).
    fn engine(&self) -> &'static str;
    /// Store a new current fact with its entities.
    fn add(&self, f: NewFact, now: &str) -> Result<Fact>;
    fn get(&self, id: &str) -> Result<Option<Fact>>;
    /// Facts passing `filter`, in [`Filter::apply`] order.
    fn list(&self, filter: &Filter) -> Result<Vec<Fact>>;
    /// The fact's whole version chain, oldest first.
    fn history(&self, id: &str) -> Result<Vec<Fact>> {
        let f = self.get(id)?.ok_or_else(|| Error::NotFound(id.into()))?;
        chain(&f, |id| self.get(id))
    }
    /// Replace the current fact `old` by `new` in one transaction: `old.valid_to = now`, the
    /// new fact is valid from `now` and linked to the old one with `SUPERSEDES`.
    fn supersede(&self, old: &str, new: NewFact, now: &str) -> Result<Fact>;
    /// End a current fact's validity (forget); its history stays.
    fn end(&self, id: &str, now: &str) -> Result<Fact>;
    /// Delete the fact and its whole version chain.
    fn erase(&self, id: &str) -> Result<()>;
    /// Current facts linked to an entity.
    fn about(&self, entity: &str) -> Result<Vec<Fact>> {
        self.list(&Filter {
            entity: Some(entity.to_string()),
            ..Filter::default()
        })
    }
    /// Change the flags of a fact in place (flags are not content, so no new version).
    fn set_flags(&self, id: &str, pinned: Option<bool>, private: Option<bool>) -> Result<Fact>;
    /// Store facts exactly as given (ids, times, flags, sources), with `SUPERSEDES` links
    /// from each fact's `supersedes`, in one transaction (restore from a backup). Fails
    /// without writing anything when an id already exists or a link points outside the store
    /// and `facts`.
    fn import(&self, facts: &[Fact]) -> Result<()>;

    // People (change add-people-v0; spec: memory-graph-store, "Typed entities and
    // interactions"). Engines store records as given; logic lives in [`people`].

    /// Insert or replace typed entities by id, in one transaction.
    fn put_entities(&self, entities: &[people::Entity]) -> Result<()>;
    /// Every typed entity, merged ones included, sorted by id.
    fn entities(&self) -> Result<Vec<people::Entity>>;
    /// Delete typed entities by id (unknown ids are ignored), in one transaction.
    fn delete_entities(&self, ids: &[String]) -> Result<()>;
    /// Insert or replace interactions by id, in one transaction.
    fn put_interactions(&self, interactions: &[people::Interaction]) -> Result<()>;
    /// Every interaction, sorted by id.
    fn interactions(&self) -> Result<Vec<people::Interaction>>;
    /// Delete interactions by id (unknown ids are ignored), in one transaction.
    fn delete_interactions(&self, ids: &[String]) -> Result<()>;
}

/// Check facts for [`MemoryGraph::import`]: ids not stored yet (`exists`), unique, and
/// `supersedes` links resolvable.
pub fn check_import(facts: &[Fact], mut exists: impl FnMut(&str) -> Result<bool>) -> Result<()> {
    let ids: std::collections::HashSet<&str> = facts.iter().map(|f| f.id.as_str()).collect();
    if ids.len() != facts.len() {
        return Err(Error::Invalid("import has duplicate fact ids".into()));
    }
    for f in facts {
        if exists(&f.id)? {
            return Err(Error::Invalid(format!("fact {} already exists", f.id)));
        }
        if let Some(o) = &f.supersedes
            && !ids.contains(o.as_str())
            && !exists(o)?
        {
            return Err(Error::Invalid(format!(
                "fact {} replaces {o}, which is neither stored nor imported",
                f.id
            )));
        }
    }
    Ok(())
}

/// New time-ordered id.
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// RFC 3339 UTC with fixed microsecond precision.
pub fn format_ts(t: jiff::Timestamp) -> String {
    t.strftime("%Y-%m-%dT%H:%M:%S%.6fZ").to_string()
}

/// Parse a client-given instant (any RFC 3339 offset) into the stored format.
pub fn parse_ts(s: &str) -> Result<String> {
    s.trim()
        .parse::<jiff::Timestamp>()
        .map(format_ts)
        .map_err(|e| Error::Invalid(format!("invalid instant `{s}` (expected RFC 3339): {e}")))
}

/// The version chain through `start` (walking `supersedes` back and `superseded_by` forward),
/// oldest first.
pub fn chain(start: &Fact, mut get: impl FnMut(&str) -> Result<Option<Fact>>) -> Result<Vec<Fact>> {
    let mut out = vec![start.clone()];
    for forward in [false, true] {
        let mut next = if forward {
            start.superseded_by.clone()
        } else {
            start.supersedes.clone()
        };
        while let Some(id) = next {
            let Some(f) = get(&id)? else { break };
            next = if forward {
                f.superseded_by.clone()
            } else {
                f.supersedes.clone()
            };
            out.push(f);
        }
    }
    out.sort_by(|a, b| {
        a.valid_from
            .cmp(&b.valid_from)
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_normalizes() {
        let f = NewFact::manual("  Пишу отчёты  ", Kind::Rule)
            .with_entities(&["ГОСТ", " гост ", ""])
            .validated()
            .unwrap();
        assert_eq!(f.text, "Пишу отчёты");
        assert_eq!(f.entities, ["гост"]);
        assert!(NewFact::manual(" ", Kind::Fact).validated().is_err());
        assert!(
            NewFact::manual(&"я".repeat(501), Kind::Fact)
                .validated()
                .is_err()
        );
    }

    #[test]
    fn text_filter_folds_yo() {
        let f = NewFact::manual("Пьёт чай", Kind::Fact)
            .into_fact(new_id(), "2026-01-01T00:00:00.000000Z");
        let q = Filter {
            text: Some("ПЬЕТ".into()),
            ..Filter::default()
        };
        assert!(q.matches(&f));
    }
}
