//! People v0 (change add-people-v0; spec: people): typed entities with stable ids, explicit
//! aliases, reversible merges, and interactions (meetings, conversations, messages).
//!
//! Engines only store and return [`Entity`] and [`Interaction`] records
//! ([`crate::MemoryGraph::put_entities`] and friends). Everything else — name folding, alias
//! resolution, merge groups, which facts belong to a person, last contact — is computed here,
//! once, so both engines behave the same.
//!
//! Identity rules (design §2):
//! - A merge never rewrites anything: the merged entity gets `merged_into` and keeps its own
//!   names, emails, facts and interactions; reads follow `merged_into` to the root. A split clears
//!   `merged_into` and everything goes back.
//! - Names match after [`fold_name`] (letter case, `ё`/`е`, diacritics, spacing). Diminutives
//!   («Ваня» for «Иван») are never guessed: they are explicit aliases. A second tier matches
//!   Russian case forms by endings («Ивана» → «Иван») for lookups the user confirms.
//! - Facts link to an entity by its id in `Fact::entities` (new facts), or by a name that
//!   resolves to exactly one entity (older facts).

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::{Error, Fact, Result};

/// Longest name or alias in characters.
pub const MAX_NAME_CHARS: usize = 100;
/// Longest interaction note in characters.
pub const MAX_NOTE_CHARS: usize = 2000;
/// Most aliases (or emails) of one entity.
pub const MAX_ALIASES: usize = 50;

/// What an entity is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityKind {
    Person,
    Org,
    Topic,
}

impl EntityKind {
    pub const ALL: [EntityKind; 3] = [EntityKind::Person, EntityKind::Org, EntityKind::Topic];

    pub fn as_str(self) -> &'static str {
        match self {
            EntityKind::Person => "person",
            EntityKind::Org => "org",
            EntityKind::Topic => "topic",
        }
    }

    pub fn parse(s: &str) -> Option<EntityKind> {
        EntityKind::ALL.into_iter().find(|k| k.as_str() == s.trim())
    }
}

/// A typed entity. Times are stored RFC 3339 UTC (see [`crate::format_ts`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entity {
    /// UUID v7, never reused.
    pub id: String,
    pub kind: EntityKind,
    /// Canonical name as the user wrote it («Иван Петров»).
    pub name: String,
    /// Other names as written («Ваня», «Petrov»), unique after [`fold_name`], sorted.
    pub aliases: Vec<String>,
    /// Lowercase email addresses (match calendar attendees), sorted.
    pub emails: Vec<String>,
    /// Never sent to cloud models, MCP clients or a backup without private data. New persons
    /// are private.
    pub private: bool,
    pub created_at: String,
    pub updated_at: String,
    /// Set when this entity was merged into another; reads follow it to the root.
    pub merged_into: Option<String>,
    pub merged_at: Option<String>,
}

impl Entity {
    /// A new entity: persons are private by default.
    pub fn new(kind: EntityKind, name: &str, now: &str) -> Entity {
        Entity {
            id: crate::new_id(),
            kind,
            name: name.trim().to_string(),
            aliases: Vec::new(),
            emails: Vec::new(),
            private: kind == EntityKind::Person,
            created_at: now.into(),
            updated_at: now.into(),
            merged_into: None,
            merged_at: None,
        }
    }

    /// Check and normalize names, aliases and emails.
    pub fn validated(mut self) -> Result<Entity> {
        self.name = clean_name(&self.name, "name")?;
        let mut seen: HashSet<String> = HashSet::from([fold_name(&self.name)]);
        let mut aliases = Vec::new();
        for a in &self.aliases {
            let a = clean_name(a, "alias")?;
            if seen.insert(fold_name(&a)) {
                aliases.push(a);
            }
        }
        aliases.sort_by_key(|a| fold_name(a));
        self.aliases = aliases;
        let mut emails: Vec<String> = Vec::new();
        for e in &self.emails {
            emails.push(clean_email(e)?);
        }
        emails.sort();
        emails.dedup();
        self.emails = emails;
        if self.aliases.len() > MAX_ALIASES || self.emails.len() > MAX_ALIASES {
            return Err(Error::Invalid(format!(
                "an entity has at most {MAX_ALIASES} aliases and {MAX_ALIASES} emails"
            )));
        }
        Ok(self)
    }

    /// The name and every alias, as written.
    pub fn names(&self) -> Vec<String> {
        let mut v = vec![self.name.clone()];
        v.extend(self.aliases.iter().cloned());
        v
    }
}

fn clean_name(s: &str, what: &str) -> Result<String> {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.is_empty() {
        return Err(Error::Invalid(format!("{what} must not be empty")));
    }
    if s.chars().count() > MAX_NAME_CHARS {
        return Err(Error::Invalid(format!(
            "{what} is longer than {MAX_NAME_CHARS} characters"
        )));
    }
    Ok(s)
}

/// A lowercase email address with one `@` and no spaces.
pub fn clean_email(s: &str) -> Result<String> {
    let e = s
        .trim()
        .trim_start_matches("mailto:")
        .trim_start_matches("MAILTO:")
        .to_lowercase();
    let ok = e.split('@').count() == 2
        && !e.starts_with('@')
        && !e.ends_with('@')
        && !e.contains(char::is_whitespace)
        && e.len() <= 254;
    if ok {
        Ok(e)
    } else {
        Err(Error::Invalid(format!("`{s}` is not an email address")))
    }
}

/// How names are compared: lowercase, `ё` → `е`, diacritics removed (`José` = `jose`), runs of
/// spaces, dots, commas and dashes become one space.
pub fn fold_name(s: &str) -> String {
    let lower = s.to_lowercase().replace('ё', "е").replace('й', "\u{1}");
    let stripped: String = lower
        .nfd()
        .filter(|c| !unicode_normalization::char::is_combining_mark(*c))
        .collect::<String>()
        .replace('\u{1}', "й");
    stripped
        .split(|c: char| c.is_whitespace() || matches!(c, '.' | ',' | '-' | '–' | '—' | '_'))
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Russian case endings stripped when comparing name forms (the second resolution tier).
const CASE_ENDINGS: &[&str] = &[
    "ами", "ями", "ого", "его", "ому", "ему", "ыми", "ими", "ом", "ем", "ой", "ей", "ою", "ею",
    "ым", "им", "ах", "ях", "а", "я", "у", "ю", "е", "и", "ы", "ь",
];

/// Possible base forms of one folded word: itself, without a case ending (at least three
/// letters left), and that base with `й` («Сергея» → «сергей»).
fn word_bases(w: &str) -> HashSet<String> {
    let mut out = HashSet::from([w.to_string()]);
    for e in CASE_ENDINGS {
        if let Some(base) = w.strip_suffix(e)
            && base.chars().count() >= 3
        {
            out.insert(base.to_string());
            out.insert(format!("{base}й"));
        }
    }
    out
}

/// Whether two names are case forms of each other («Ивана Петрова» and «Иван Петров»): same
/// number of words and every pair of words shares a base form.
pub fn same_name_forms(a: &str, b: &str) -> bool {
    let (a, b) = (fold_name(a), fold_name(b));
    let (wa, wb): (Vec<&str>, Vec<&str>) = (a.split(' ').collect(), b.split(' ').collect());
    !a.is_empty()
        && wa.len() == wb.len()
        && wa
            .iter()
            .zip(&wb)
            .all(|(x, y)| !word_bases(x).is_disjoint(&word_bases(y)))
}

/// Folded words of free text (letters and digits; everything else separates).
fn text_words(text: &str) -> Vec<String> {
    fold_name(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

/// Whether every word of the query `q` matches a different word of `name`: equal, a case form
/// of it, or (three letters or more) its prefix. «Иван», «Ивана», «Петр» are in «Иван
/// Петров»; «Ив» and «Ванечка» are not.
pub fn name_contains(name: &str, q: &str) -> bool {
    let (n, q) = (fold_name(name), fold_name(q));
    if n.is_empty() || q.is_empty() {
        return false;
    }
    let nw: Vec<&str> = n.split(' ').collect();
    let qw: Vec<&str> = q.split(' ').collect();
    if qw.len() > nw.len() {
        return false;
    }
    let mut used = vec![false; nw.len()];
    qw.iter().all(|x| {
        let xb = word_bases(x);
        let hit = (0..nw.len()).find(|&i| {
            !used[i]
                && (!xb.is_disjoint(&word_bases(nw[i]))
                    || (x.chars().count() >= 3 && nw[i].starts_with(x)))
        });
        if let Some(i) = hit {
            used[i] = true;
        }
        hit.is_some()
    })
}

/// How well every word of the query `q` matches a word of `text` (change
/// unified-command-search): `None` when some query word matches no word; else 3 when the text
/// starts with the query, 2 when every query word is a whole word or a case form of one, 1 when
/// some are only prefixes. A word matches when equal, a case form ([`same_name_forms`] bases) or
/// a prefix of the word — never a subsequence, so «Иван» does not match «Скрыть или показать
/// боковую панель». One-letter query words must be whole words.
pub fn text_match(text: &str, q: &str) -> Option<u8> {
    let qw = text_words(q);
    if qw.is_empty() {
        return None;
    }
    let tw = text_words(text);
    let mut all_whole = true;
    for x in &qw {
        let xb = word_bases(x);
        let mut best: Option<bool> = None; // Some(true): whole word or case form
        for w in &tw {
            if w == x || !xb.is_disjoint(&word_bases(w)) {
                best = Some(true);
                break;
            }
            if x.chars().count() >= 2 && w.starts_with(x.as_str()) {
                best = Some(false);
            }
        }
        all_whole &= best?;
    }
    let joined = qw.join(" ");
    Some(if tw.join(" ").starts_with(&joined) {
        3
    } else if all_whole {
        2
    } else {
        1
    })
}

/// What a meeting record is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InteractionKind {
    /// встреча
    Meeting,
    /// разговор (call or talk)
    Conversation,
    /// сообщение
    Message,
}

impl InteractionKind {
    pub const ALL: [InteractionKind; 3] = [
        InteractionKind::Meeting,
        InteractionKind::Conversation,
        InteractionKind::Message,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            InteractionKind::Meeting => "meeting",
            InteractionKind::Conversation => "conversation",
            InteractionKind::Message => "message",
        }
    }

    pub fn parse(s: &str) -> Option<InteractionKind> {
        InteractionKind::ALL
            .into_iter()
            .find(|k| k.as_str() == s.trim())
    }
}

/// Where an interaction record came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum InteractionSource {
    /// Typed by the user (CLI, app).
    Manual,
    /// A calendar occurrence (`<account>:<uid>:<instance>` as the composer names events).
    Calendar { event_id: String },
    /// A Telegram message to the bot.
    Telegram { message_id: String },
    /// A conversation event (capture from chat, the `interaction_add` tool).
    Chat { thread_id: String, seq: u64 },
}

/// A meeting, conversation or message with one or more people on a calendar date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Interaction {
    pub id: String,
    pub kind: InteractionKind,
    /// The user's calendar date `YYYY-MM-DD`, computed by code (lh-time), never by a model.
    pub date: String,
    /// Entity ids as recorded (a later merge does not rewrite them).
    pub people: Vec<String>,
    pub note: String,
    pub source: InteractionSource,
    pub private: bool,
    pub recorded_at: String,
}

impl Interaction {
    /// Check the date, people and note.
    pub fn validated(mut self) -> Result<Interaction> {
        self.date = self.date.trim().to_string();
        if self.date.parse::<jiff::civil::Date>().is_err() || self.date.len() != 10 {
            return Err(Error::Invalid(format!(
                "interaction date `{}` is not YYYY-MM-DD",
                self.date
            )));
        }
        let mut seen = HashSet::new();
        self.people.retain(|p| seen.insert(p.clone()));
        if self.people.is_empty() {
            return Err(Error::Invalid(
                "an interaction needs at least one person".into(),
            ));
        }
        self.note = self.note.trim().to_string();
        if self.note.chars().count() > MAX_NOTE_CHARS {
            return Err(Error::Invalid(format!(
                "the note is longer than {MAX_NOTE_CHARS} characters"
            )));
        }
        Ok(self)
    }
}

/// The result of looking a name up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    None,
    /// Exactly one root entity.
    One(String),
    /// Several root entities share the name: ask the user.
    Many(Vec<String>),
}

impl Resolution {
    pub fn one(&self) -> Option<&str> {
        match self {
            Resolution::One(id) => Some(id),
            _ => None,
        }
    }
}

/// Every entity of a store with the derived views (roots, groups, names).
#[derive(Debug, Clone, Default)]
pub struct Directory {
    by_id: BTreeMap<String, Entity>,
}

impl Directory {
    pub fn new(all: Vec<Entity>) -> Directory {
        Directory {
            by_id: all.into_iter().map(|e| (e.id.clone(), e)).collect(),
        }
    }

    pub fn get(&self, id: &str) -> Option<&Entity> {
        self.by_id.get(id)
    }

    pub fn all(&self) -> impl Iterator<Item = &Entity> {
        self.by_id.values()
    }

    /// The entity `id` ends up in after following merges (itself when not merged).
    pub fn root(&self, id: &str) -> Option<&Entity> {
        let mut e = self.by_id.get(id)?;
        let mut seen = HashSet::new();
        while let Some(next) = e.merged_into.as_deref() {
            if !seen.insert(e.id.clone()) {
                break; // a cycle (never written by this code); stop where we are
            }
            match self.by_id.get(next) {
                Some(n) => e = n,
                None => break,
            }
        }
        Some(e)
    }

    /// Root entities (not merged into another), optionally of one kind, sorted by name.
    pub fn roots(&self, kind: Option<EntityKind>) -> Vec<&Entity> {
        let mut v: Vec<&Entity> = self
            .by_id
            .values()
            .filter(|e| e.merged_into.is_none() && kind.is_none_or(|k| e.kind == k))
            .collect();
        v.sort_by(|a, b| {
            fold_name(&a.name)
                .cmp(&fold_name(&b.name))
                .then(a.id.cmp(&b.id))
        });
        v
    }

    /// The root and every entity merged into it (directly or through others), root first,
    /// then by merge time.
    pub fn group(&self, root: &str) -> Vec<&Entity> {
        let Some(r) = self.root(root) else {
            return Vec::new();
        };
        let rid = r.id.clone();
        let mut members: Vec<&Entity> = self
            .by_id
            .values()
            .filter(|e| e.id != rid && self.root(&e.id).is_some_and(|x| x.id == rid))
            .collect();
        members.sort_by(|a, b| a.merged_at.cmp(&b.merged_at).then(a.id.cmp(&b.id)));
        let mut v = vec![r];
        v.extend(members);
        v
    }

    /// Ids of the group of `root`.
    pub fn group_ids(&self, root: &str) -> BTreeSet<String> {
        self.group(root).into_iter().map(|e| e.id.clone()).collect()
    }

    /// Every name of the group (canonical names and aliases), as written, without folded
    /// duplicates; the root's name first.
    pub fn group_names(&self, root: &str) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for e in self.group(root) {
            for n in e.names() {
                if seen.insert(fold_name(&n)) {
                    out.push(n);
                }
            }
        }
        out
    }

    /// Every email of the group.
    pub fn group_emails(&self, root: &str) -> BTreeSet<String> {
        self.group(root)
            .into_iter()
            .flat_map(|e| e.emails.iter().cloned())
            .collect()
    }

    fn roots_where(&self, kind: Option<EntityKind>, hit: impl Fn(&str) -> bool) -> Vec<String> {
        let mut out: BTreeSet<String> = BTreeSet::new();
        for e in self.by_id.values() {
            if kind.is_some_and(|k| e.kind != k) {
                continue;
            }
            if e.names().iter().any(|n| hit(n))
                && let Some(r) = self.root(&e.id)
            {
                out.insert(r.id.clone());
            }
        }
        out.into_iter().collect()
    }

    fn verdict(v: Vec<String>) -> Resolution {
        match v.len() {
            0 => Resolution::None,
            1 => Resolution::One(v.into_iter().next().expect("one")),
            _ => Resolution::Many(v),
        }
    }

    /// Exact lookup: an id (of the entity or one merged into it), an email, or a name/alias
    /// equal after [`fold_name`]. Used where nobody confirms the match (waiting items).
    pub fn resolve_exact(&self, q: &str, kind: Option<EntityKind>) -> Resolution {
        let q = q.trim();
        if let Some(r) = self.root(q).filter(|r| kind.is_none_or(|k| r.kind == k)) {
            return Resolution::One(r.id.clone());
        }
        if q.contains('@')
            && let Ok(mail) = clean_email(q)
        {
            let mut out: BTreeSet<String> = BTreeSet::new();
            for e in self.by_id.values() {
                if kind.is_none_or(|k| e.kind == k)
                    && e.emails.contains(&mail)
                    && let Some(r) = self.root(&e.id)
                {
                    out.insert(r.id.clone());
                }
            }
            return Self::verdict(out.into_iter().collect());
        }
        let f = fold_name(q);
        if f.is_empty() {
            return Resolution::None;
        }
        Self::verdict(self.roots_where(kind, |n| fold_name(n) == f))
    }

    /// [`Directory::resolve_exact`], then names that are case forms of `q` ([`same_name_forms`]: («Ивана
    /// Петрова» → «Иван Петров»), then names that contain every word of `q` as a word, a case
    /// form or a prefix of at least three letters ([`name_contains`]: «Иван», «Ивана», «Петр» →
    /// «Иван Петров»; change fix-acceptance-2026-12-03). Each tier answers only when it finds
    /// something; several roots are [`Resolution::Many`]. Used where the user sees and confirms
    /// the match.
    pub fn resolve(&self, q: &str, kind: Option<EntityKind>) -> Resolution {
        let exact = self.resolve_exact(q, kind);
        if exact != Resolution::None {
            return exact;
        }
        let forms = self.roots_where(kind, |n| same_name_forms(n, q));
        if !forms.is_empty() {
            return Self::verdict(forms);
        }
        Self::verdict(self.roots_where(kind, |n| name_contains(n, q)))
    }

    /// Person roots whose name or alias `text` mentions: every word of the name is a word of
    /// the text or a case form of one («встретил Ивана Петрова» names «Иван Петров»). Sorted
    /// by id (change fix-acceptance-2026-12-03).
    pub fn persons_named(&self, text: &str) -> Vec<String> {
        let words: Vec<HashSet<String>> = text_words(text).iter().map(|w| word_bases(w)).collect();
        if words.is_empty() {
            return Vec::new();
        }
        self.roots_where(Some(EntityKind::Person), |n| {
            let f = fold_name(n);
            !f.is_empty()
                && f.split(' ').all(|nw| {
                    let b = word_bases(nw);
                    words.iter().any(|tw| !tw.is_disjoint(&b))
                })
        })
    }

    /// `text` without the words that are names of the group of `root` (or case forms of
    /// them), for comparing what is said about a person («Иван Петров — ищет дизайнера» →
    /// «ищет дизайнера»).
    pub fn without_names(&self, root: &str, text: &str) -> String {
        let names: Vec<HashSet<String>> = self
            .group_names(root)
            .iter()
            .flat_map(|n| fold_name(n).split(' ').map(word_bases).collect::<Vec<_>>())
            .collect();
        text_words(text)
            .into_iter()
            .filter(|w| {
                let b = word_bases(w);
                !names.iter().any(|n| !n.is_disjoint(&b))
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// Person roots a fact text with its entity names is about: entities that are person ids
    /// or resolve to one person by name or case form, and persons the text names
    /// ([`Directory::persons_named`]). Sorted, without duplicates.
    pub fn persons_of(&self, text: &str, entities: &[String]) -> Vec<String> {
        let mut out: BTreeSet<String> = self.persons_named(text).into_iter().collect();
        for e in entities {
            let hit = match self.root(e) {
                Some(r) => Some(r.clone()),
                None => {
                    let exact = self.resolve_exact(e, Some(EntityKind::Person));
                    let r = if exact == Resolution::None {
                        Self::verdict(
                            self.roots_where(Some(EntityKind::Person), |n| same_name_forms(n, e)),
                        )
                    } else {
                        exact
                    };
                    r.one().and_then(|id| self.get(id)).cloned()
                }
            };
            if let Some(r) = hit.filter(|r| r.kind == EntityKind::Person) {
                out.insert(r.id);
            }
        }
        out.into_iter().collect()
    }

    /// Whether `fact` is about the group of `root`: it names an id of the group, or a name
    /// of the group that resolves to this root alone.
    pub fn fact_is_about(&self, root: &str, fact: &Fact) -> bool {
        let ids = self.group_ids(root);
        fact.entities
            .iter()
            .any(|e| ids.contains(e.as_str()) || self.resolve_exact(e, None).one() == Some(root))
    }

    /// Interactions of the group of `root`, newest date first.
    pub fn interactions_of<'a>(&self, root: &str, all: &'a [Interaction]) -> Vec<&'a Interaction> {
        let ids = self.group_ids(root);
        let mut v: Vec<&Interaction> = all
            .iter()
            .filter(|i| i.people.iter().any(|p| ids.contains(p)))
            .collect();
        v.sort_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
        v
    }

    /// Root entities of an interaction's people (merged ones shown as their root).
    pub fn people_of(&self, i: &Interaction) -> Vec<&Entity> {
        let mut seen = HashSet::new();
        i.people
            .iter()
            .filter_map(|p| self.root(p))
            .filter(|e| seen.insert(e.id.clone()))
            .collect()
    }

    /// Whether the group of `root` holds any private entity (then the person is private).
    pub fn group_private(&self, root: &str) -> bool {
        self.group(root).iter().any(|e| e.private)
    }
}

/// `source` merged into `target`: both roots of the same kind. Returns the changed `source`.
pub fn merge(dir: &Directory, target: &str, source: &str, now: &str) -> Result<Entity> {
    let t = dir
        .get(target)
        .ok_or_else(|| Error::Missing(format!("entity {target} not found")))?;
    let s = dir
        .get(source)
        .ok_or_else(|| Error::Missing(format!("entity {source} not found")))?;
    if t.id == s.id {
        return Err(Error::Invalid("cannot merge an entity into itself".into()));
    }
    if t.merged_into.is_some() || s.merged_into.is_some() {
        return Err(Error::Invalid(
            "both entities must be current (not merged into another)".into(),
        ));
    }
    if t.kind != s.kind {
        return Err(Error::Invalid(format!(
            "cannot merge a {} into a {}",
            s.kind.as_str(),
            t.kind.as_str()
        )));
    }
    let mut s = s.clone();
    s.merged_into = Some(t.id.clone());
    s.merged_at = Some(now.into());
    s.updated_at = now.into();
    Ok(s)
}

/// Undo the merge of `id`: it becomes a root again with its own names, facts and
/// interactions. Returns the changed entity.
pub fn split(dir: &Directory, id: &str, now: &str) -> Result<Entity> {
    let e = dir
        .get(id)
        .ok_or_else(|| Error::Missing(format!("entity {id} not found")))?;
    if e.merged_into.is_none() {
        return Err(Error::Invalid(format!(
            "«{}» is not merged into another entity",
            e.name
        )));
    }
    let mut e = e.clone();
    e.merged_into = None;
    e.merged_at = None;
    e.updated_at = now.into();
    Ok(e)
}

/// Days between two calendar dates (`to - from`), `None` when one does not parse.
pub fn days_between(from: &str, to: &str) -> Option<i64> {
    let a: jiff::civil::Date = from.parse().ok()?;
    let b: jiff::civil::Date = to.parse().ok()?;
    let span = a.until((jiff::Unit::Day, b)).ok()?;
    Some(i64::from(span.get_days()))
}

/// Last contact and contact count of a person (computed by code, design §4).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Contact {
    /// Latest date of a past or today's contact.
    pub last: Option<String>,
    /// `today - last` in days.
    pub days_ago: Option<i64>,
    /// Contacts on or before today.
    pub count: usize,
}

/// Last contact from interaction dates and dates of past calendar meetings with the person;
/// dates after `today` do not count.
pub fn contact(dates: impl IntoIterator<Item = String>, today: &str) -> Contact {
    let past: Vec<String> = dates.into_iter().filter(|d| d.as_str() <= today).collect();
    let last = past.iter().max().cloned();
    Contact {
        days_ago: last.as_deref().and_then(|l| days_between(l, today)),
        last,
        count: past.len(),
    }
}

/// Entities to create for fact entity names that no entity covers yet (design §5, the
/// migration of entity names to typed entities). A name linked by a `person` fact becomes a
/// private person, any other a topic. Running it again creates nothing.
pub fn migrate_names(dir: &Directory, facts: &[Fact], now: &str) -> Vec<Entity> {
    let mut kinds: BTreeMap<String, EntityKind> = BTreeMap::new();
    for f in facts {
        for e in &f.entities {
            if dir.get(e).is_some() {
                continue; // already an entity id
            }
            let k = kinds.entry(e.clone()).or_insert(EntityKind::Topic);
            if f.kind == crate::Kind::Person {
                *k = EntityKind::Person;
            }
        }
    }
    let mut out: Vec<Entity> = Vec::new();
    let mut made: HashSet<String> = HashSet::new();
    for (name, kind) in kinds {
        if dir.resolve_exact(&name, None) != Resolution::None || !made.insert(fold_name(&name)) {
            continue;
        }
        let mut e = Entity::new(kind, &name, now);
        if kind == EntityKind::Person {
            e.private = true;
        }
        if let Ok(e) = e.validated() {
            out.push(e);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "2026-12-01T09:00:00.000000Z";

    fn person(name: &str, aliases: &[&str]) -> Entity {
        let mut e = Entity::new(EntityKind::Person, name, T);
        e.aliases = aliases.iter().map(|s| s.to_string()).collect();
        e.validated().unwrap()
    }

    #[test]
    fn folding_ignores_case_yo_and_diacritics() {
        assert_eq!(fold_name("  Пётр   ПЕТРОВ "), "петр петров");
        assert_eq!(fold_name("José Müller"), "jose muller");
        assert_eq!(
            fold_name("Андрей"),
            "андрей",
            "й is a letter, not и + breve"
        );
        assert_eq!(fold_name("Анна-Мария"), "анна мария");
    }

    #[test]
    fn alias_resolution() {
        let ivan = person("Иван Петров", &["Ваня", "Иван"]);
        let mut ivan2 = person("Иван Сидоров", &["Иван"]);
        ivan2.emails = vec!["ivan@sidorov.ru".into()];
        let ivan2 = ivan2.validated().unwrap();
        let sber = Entity::new(EntityKind::Org, "Сбер", T).validated().unwrap();
        let d = Directory::new(vec![ivan.clone(), ivan2.clone(), sber.clone()]);
        assert_eq!(d.resolve("ваня", None), Resolution::One(ivan.id.clone()));
        assert_eq!(d.resolve("ИВАН ПЕТРОВ", None).one(), Some(ivan.id.as_str()));
        assert!(matches!(d.resolve("Иван", None), Resolution::Many(v) if v.len() == 2));
        assert_eq!(
            d.resolve("Ivan@Sidorov.ru", None).one(),
            Some(ivan2.id.as_str())
        );
        assert_eq!(d.resolve(&ivan.id, None).one(), Some(ivan.id.as_str()));
        // case forms by stems, never diminutives
        assert_eq!(
            d.resolve("Ивана Петрова", None).one(),
            Some(ivan.id.as_str())
        );
        assert_eq!(d.resolve_exact("Ивана Петрова", None), Resolution::None);
        assert_eq!(d.resolve("Ванечка", None), Resolution::None);
        assert_eq!(
            d.resolve("Сбер", Some(EntityKind::Person)),
            Resolution::None
        );
        assert_eq!(
            d.resolve("сбер", Some(EntityKind::Org)).one(),
            Some(sber.id.as_str())
        );
    }

    /// Scenario: First name resolves to the only person with it (fix-acceptance-2026-12-03).
    /// unified-command-search "No misleading fuzzy matches" (word starts only, Cyrillic).
    #[test]
    fn text_match_by_word_starts_only() {
        assert_eq!(text_match("Иван Петров", "Иван"), Some(3));
        assert_eq!(text_match("Иван Петров", "петров"), Some(2));
        assert_eq!(text_match("Встреча с Иваном", "иван"), Some(2));
        assert_eq!(text_match("Иван Петров", "Пет"), Some(1));
        assert_eq!(text_match("Ёлка на площади", "елка"), Some(3));
        assert_eq!(
            text_match("Скрыть или показать боковую панель", "Иван"),
            None
        );
        assert_eq!(text_match("Иван Петров", "Ивн"), None);
        assert_eq!(text_match("Иван Петров", "ван"), None);
        assert_eq!(text_match("Иван Петров", "и"), None);
        assert_eq!(text_match("Отчёт «Q4» для Ивана", "отчет q4"), Some(3));
        assert_eq!(text_match("Отчёт «Q4»", "отчет иван"), None);
        assert_eq!(text_match("anything", "  "), None);
    }

    #[test]
    fn first_name_resolves_to_the_only_person_with_it() {
        let ivan = person("Иван Петров", &[]);
        let anna = person("Анна Смирнова", &["Аня"]);
        let d = Directory::new(vec![ivan.clone(), anna.clone()]);
        for q in [
            "Иван",
            "иван",
            "Ивана",
            "Петров",
            "Петрова",
            "Петр",
            "иван петр",
        ] {
            assert_eq!(d.resolve(q, None).one(), Some(ivan.id.as_str()), "{q}");
        }
        assert_eq!(
            d.resolve("Смирнову", Some(EntityKind::Person)).one(),
            Some(anna.id.as_str())
        );
        for q in ["Ив", "Иван Петров Сидоров", "Ванечка", "Олег"] {
            assert_eq!(d.resolve(q, None), Resolution::None, "{q}");
        }
        assert_eq!(d.resolve_exact("Иван", None), Resolution::None);
    }

    /// Scenario: A first name shared by several persons is ambiguous.
    #[test]
    fn shared_first_name_is_ambiguous() {
        let a = person("Иван Петров", &[]);
        let b = person("Иван Сидоров", &[]);
        let d = Directory::new(vec![a.clone(), b.clone()]);
        let Resolution::Many(v) = d.resolve("Иван", None) else {
            panic!("expected many")
        };
        assert_eq!(v.len(), 2);
        assert_eq!(d.resolve("Ивана Сидорова", None).one(), Some(b.id.as_str()));
        assert_eq!(d.resolve("Сидоров", None).one(), Some(b.id.as_str()));
    }

    #[test]
    fn persons_named_in_text() {
        let ivan = person("Иван Петров", &[]);
        let masha = person("Мария", &["Маша"]);
        let org = Entity::new(EntityKind::Org, "Сбер", T).validated().unwrap();
        let d = Directory::new(vec![ivan.clone(), masha.clone(), org]);
        assert_eq!(
            d.persons_named("Встретил Ивана Петрова, он ищет дизайнера"),
            std::slice::from_ref(&ivan.id)
        );
        assert_eq!(
            d.persons_named("Иван Петров — ищет дизайнера; телефон: +7…"),
            std::slice::from_ref(&ivan.id)
        );
        assert!(
            d.persons_named("Иван ищет дизайнера").is_empty(),
            "surname missing"
        );
        assert_eq!(
            d.persons_named("Поздравить Машу"),
            std::slice::from_ref(&masha.id)
        );
        assert!(d.persons_named("Работает в Сбере").is_empty());
        assert!(d.persons_named("Пишу отчёты по ГОСТ").is_empty());
        let mut both = vec![ivan.id.clone(), masha.id.clone()];
        both.sort();
        assert_eq!(
            d.persons_of(
                "ищет дизайнера",
                &["Ивана Петрова".into(), masha.id.clone()]
            ),
            both
        );
        assert!(d.persons_of("ищет дизайнера", &["сбер".into()]).is_empty());
    }

    #[test]
    fn merge_and_split_keep_provenance() {
        let a = person("Иван Петров", &[]);
        let b = person("Ваня", &["Ванечка"]);
        let d = Directory::new(vec![a.clone(), b.clone()]);
        let merged = merge(&d, &a.id, &b.id, T).unwrap();
        assert_eq!(merged.merged_into.as_deref(), Some(a.id.as_str()));
        assert_eq!(merged.aliases, b.aliases, "names stay on the merged entity");
        let d = Directory::new(vec![a.clone(), merged.clone()]);
        assert_eq!(d.root(&b.id).unwrap().id, a.id);
        assert_eq!(d.resolve("Ванечка", None).one(), Some(a.id.as_str()));
        assert_eq!(d.roots(Some(EntityKind::Person)).len(), 1);
        assert_eq!(d.group_names(&a.id), ["Иван Петров", "Ваня", "Ванечка"]);
        assert!(merge(&d, &a.id, &b.id, T).is_err(), "already merged");
        let back = split(&d, &b.id, T).unwrap();
        let d = Directory::new(vec![a.clone(), back]);
        assert_eq!(d.resolve("Ванечка", None).one(), Some(b.id.as_str()));
        assert!(split(&d, &a.id, T).is_err());
        let org = Entity::new(EntityKind::Org, "Сбер", T);
        let d = Directory::new(vec![a.clone(), org.clone()]);
        assert!(merge(&d, &a.id, &org.id, T).is_err(), "kinds differ");
    }

    #[test]
    fn last_contact_is_computed_by_code() {
        let c = contact(
            [
                "2026-11-01".to_string(),
                "2026-11-20".into(),
                "2026-12-10".into(),
            ],
            "2026-12-03",
        );
        assert_eq!(c.last.as_deref(), Some("2026-11-20"));
        assert_eq!(c.days_ago, Some(13));
        assert_eq!(c.count, 2);
        assert_eq!(
            contact(Vec::<String>::new(), "2026-12-03"),
            Contact::default()
        );
        assert_eq!(days_between("2026-02-28", "2026-03-01"), Some(1));
    }

    #[test]
    fn migration_types_names() {
        let f1 = crate::NewFact::manual("Иван ищет дизайнера", crate::Kind::Person)
            .with_entities(&["Иван"])
            .validated()
            .unwrap()
            .into_fact("f1".into(), T);
        let f2 = crate::NewFact::manual("Окончил магистратуру", crate::Kind::Fact)
            .with_entities(&["образование", "иван"])
            .validated()
            .unwrap()
            .into_fact("f2".into(), T);
        let d = Directory::default();
        let made = migrate_names(&d, &[f1.clone(), f2.clone()], T);
        let kinds: Vec<(&str, EntityKind, bool)> = made
            .iter()
            .map(|e| (e.name.as_str(), e.kind, e.private))
            .collect();
        assert_eq!(
            kinds,
            [
                ("иван", EntityKind::Person, true),
                ("образование", EntityKind::Topic, false)
            ]
        );
        let d = Directory::new(made);
        assert!(migrate_names(&d, &[f1.clone(), f2], T).is_empty());
        let ivan = d.resolve("Иван", None).one().unwrap().to_string();
        assert!(d.fact_is_about(&ivan, &f1));
    }

    #[test]
    fn name_forms() {
        for (a, b) in [
            ("Иван Петров", "Ивана Петрова"),
            ("Сергей", "Сергея"),
            ("Мария", "Марии"),
            ("Анна", "Анной"),
            ("Олег", "Олегом"),
        ] {
            assert!(same_name_forms(a, b), "{a} ~ {b}");
        }
        for (a, b) in [("Анна", "Антон"), ("Иван", "Ваня"), ("Иван Петров", "Иван")]
        {
            assert!(!same_name_forms(a, b), "{a} !~ {b}");
        }
    }

    #[test]
    fn interaction_validation() {
        let i = Interaction {
            id: "i".into(),
            kind: InteractionKind::Meeting,
            date: "2026-12-03".into(),
            people: vec!["a".into(), "a".into()],
            note: "  ищет дизайнера ".into(),
            source: InteractionSource::Manual,
            private: true,
            recorded_at: T.into(),
        };
        let v = i.clone().validated().unwrap();
        assert_eq!((v.people.len(), v.note.as_str()), (1, "ищет дизайнера"));
        assert!(
            Interaction {
                date: "3 декабря".into(),
                ..i.clone()
            }
            .validated()
            .is_err()
        );
        assert!(
            Interaction {
                people: vec![],
                ..i
            }
            .validated()
            .is_err()
        );
    }
}
