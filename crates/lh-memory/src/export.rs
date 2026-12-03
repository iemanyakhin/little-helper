//! Deterministic export of the memory store (spec: git-backup, "Deterministic export";
//! add-git-backup design §2): `facts.jsonl` and `entities.jsonl`, one JSON object per line,
//! keys in a fixed order, sorted by id, confidence with fixed precision. Exporting the same
//! store twice gives byte-identical text. [`parse_facts`] reads `facts.jsonl` back for restore.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::{Error, Fact, Kind, Result, Source};

/// File names inside the backup repository.
pub const FACTS_FILE: &str = "facts.jsonl";
pub const ENTITIES_FILE: &str = "entities.jsonl";
/// Typed entities (change add-people-v0).
pub const NODES_FILE: &str = "nodes.jsonl";
/// Interactions (change add-people-v0).
pub const INTERACTIONS_FILE: &str = "interactions.jsonl";

/// Version of the line format (written into the README).
pub const FORMAT_VERSION: u32 = 2;

/// One line of `facts.jsonl`. Field order here is the key order on disk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct FactLine {
    id: String,
    text: String,
    kind: Kind,
    entities: Vec<String>,
    scope: String,
    valid_from: String,
    valid_to: Option<String>,
    recorded_at: String,
    source: Source,
    confidence: f64,
    private: bool,
    pinned: bool,
    supersedes: Option<String>,
    superseded_by: Option<String>,
}

/// One line of `entities.jsonl`: an entity and the exported facts linked to it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct EntityLine {
    name: String,
    facts: Vec<String>,
}

/// Confidence rounded to 4 decimals, so float noise never changes the file.
fn fixed(x: f64) -> f64 {
    (x * 10_000.0).round() / 10_000.0
}

/// The export of a store.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Export {
    /// `facts.jsonl` content.
    pub facts: String,
    /// `entities.jsonl` content.
    pub entities: String,
    /// Exported facts (current and past).
    pub fact_count: usize,
    pub entity_count: usize,
    /// Facts left out because they, or a version in their chain, are private.
    pub private_excluded: usize,
}

/// Ids of facts whose version chain contains a private fact (an older version of a fact
/// marked private would otherwise leak its text).
fn private_chains(facts: &[Fact]) -> HashSet<String> {
    let by_id: HashMap<&str, &Fact> = facts.iter().map(|f| (f.id.as_str(), f)).collect();
    let mut out = HashSet::new();
    for f in facts.iter().filter(|f| f.private) {
        if out.contains(&f.id) {
            continue;
        }
        let chain = crate::chain(f, |id| Ok(by_id.get(id).map(|f| (*f).clone())))
            .unwrap_or_else(|_| vec![f.clone()]);
        out.extend(chain.into_iter().map(|f| f.id));
    }
    out
}

/// Export `facts` (every fact of the store, current and past). Private chains are left out
/// unless `include_private`.
pub fn export(facts: &[Fact], include_private: bool) -> Export {
    let excluded = if include_private {
        HashSet::new()
    } else {
        private_chains(facts)
    };
    let mut kept: Vec<&Fact> = facts.iter().filter(|f| !excluded.contains(&f.id)).collect();
    kept.sort_by(|a, b| a.id.cmp(&b.id));
    let mut out = Export {
        private_excluded: facts.len() - kept.len(),
        fact_count: kept.len(),
        ..Export::default()
    };
    let mut entities: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for f in &kept {
        let line = FactLine {
            id: f.id.clone(),
            text: f.text.clone(),
            kind: f.kind,
            entities: crate::normalize_entities(&f.entities),
            scope: f.scope.clone(),
            valid_from: f.valid_from.clone(),
            valid_to: f.valid_to.clone(),
            recorded_at: f.recorded_at.clone(),
            source: f.source.clone(),
            confidence: fixed(f.confidence),
            private: f.private,
            pinned: f.pinned,
            // links to excluded facts are dropped (never the case: chains go as a whole)
            supersedes: f.supersedes.clone(),
            superseded_by: f.superseded_by.clone(),
        };
        out.facts
            .push_str(&serde_json::to_string(&line).expect("fact line"));
        out.facts.push('\n');
        for e in &f.entities {
            entities.entry(e).or_default().insert(&f.id);
        }
    }
    out.entity_count = entities.len();
    for (name, ids) in entities {
        let line = EntityLine {
            name: name.to_string(),
            facts: ids.into_iter().map(str::to_string).collect(),
        };
        out.entities
            .push_str(&serde_json::to_string(&line).expect("entity line"));
        out.entities.push('\n');
    }
    out
}

/// The export of typed entities and interactions (`nodes.jsonl`, `interactions.jsonl`),
/// sorted by id, one JSON object per line. Private entities are left out unless
/// `include_private`, and so is every interaction that is private or names a left-out entity.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PeopleExport {
    pub nodes: String,
    pub interactions: String,
    pub node_count: usize,
    pub interaction_count: usize,
    pub private_excluded: usize,
}

pub fn export_people(
    entities: &[crate::people::Entity],
    interactions: &[crate::people::Interaction],
    include_private: bool,
) -> PeopleExport {
    let mut e: Vec<&crate::people::Entity> = entities
        .iter()
        .filter(|e| include_private || !e.private)
        .collect();
    e.sort_by(|a, b| a.id.cmp(&b.id));
    let kept: HashSet<&str> = e.iter().map(|e| e.id.as_str()).collect();
    let known: HashSet<&str> = entities.iter().map(|e| e.id.as_str()).collect();
    let mut i: Vec<&crate::people::Interaction> = interactions
        .iter()
        .filter(|i| {
            include_private
                || (!i.private
                    && i.people
                        .iter()
                        .all(|p| kept.contains(p.as_str()) || !known.contains(p.as_str())))
        })
        .collect();
    i.sort_by(|a, b| a.id.cmp(&b.id));
    let mut out = PeopleExport {
        node_count: e.len(),
        interaction_count: i.len(),
        private_excluded: entities.len() - e.len() + interactions.len() - i.len(),
        ..PeopleExport::default()
    };
    for x in e {
        out.nodes
            .push_str(&serde_json::to_string(x).expect("entity line"));
        out.nodes.push('\n');
    }
    for x in i {
        out.interactions
            .push_str(&serde_json::to_string(x).expect("interaction line"));
        out.interactions.push('\n');
    }
    out
}

/// Read `nodes.jsonl` and `interactions.jsonl` (missing files are empty text).
pub fn parse_people(
    nodes: &str,
    interactions: &str,
) -> Result<(Vec<crate::people::Entity>, Vec<crate::people::Interaction>)> {
    fn lines<T: serde::de::DeserializeOwned>(text: &str, file: &str) -> Result<Vec<T>> {
        text.lines()
            .enumerate()
            .filter(|(_, l)| !l.trim().is_empty())
            .map(|(i, l)| {
                serde_json::from_str(l)
                    .map_err(|e| Error::Invalid(format!("{file} line {}: {e}", i + 1)))
            })
            .collect()
    }
    Ok((
        lines(nodes, NODES_FILE)?,
        lines(interactions, INTERACTIONS_FILE)?,
    ))
}

/// Read `facts.jsonl`: every line must be a fact; ids unique; `supersedes` links point to
/// facts in the file.
pub fn parse_facts(text: &str) -> Result<Vec<Fact>> {
    let mut facts = Vec::new();
    let mut ids = HashSet::new();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let l: FactLine = serde_json::from_str(line)
            .map_err(|e| Error::Invalid(format!("{FACTS_FILE} line {}: {e}", i + 1)))?;
        if !ids.insert(l.id.clone()) {
            return Err(Error::Invalid(format!(
                "{FACTS_FILE} line {}: duplicate id {}",
                i + 1,
                l.id
            )));
        }
        facts.push(Fact {
            id: l.id,
            text: l.text,
            kind: l.kind,
            entities: crate::normalize_entities(&l.entities),
            scope: l.scope,
            valid_from: l.valid_from,
            valid_to: l.valid_to,
            recorded_at: l.recorded_at,
            source: l.source,
            confidence: l.confidence,
            private: l.private,
            pinned: l.pinned,
            supersedes: l.supersedes,
            superseded_by: l.superseded_by,
        });
    }
    for f in &facts {
        for link in [&f.supersedes, &f.superseded_by].into_iter().flatten() {
            if !ids.contains(link) {
                return Err(Error::Invalid(format!(
                    "{FACTS_FILE}: fact {} links to {link}, which is not in the file",
                    f.id
                )));
            }
        }
    }
    Ok(facts)
}

/// What changed between two exports, for the commit message (spec: git-backup, "Automatic
/// commits").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Summary {
    /// New facts that replace nothing.
    pub added: usize,
    /// New versions of facts.
    pub edited: usize,
    /// Facts whose validity ended without a new version.
    pub forgotten: usize,
    /// Version chains that left the export while the store no longer has them.
    pub erased: usize,
    /// Facts that left the export because they became private.
    pub made_private: usize,
    /// Facts whose pinned/private flags changed in place.
    pub flags: usize,
}

impl Summary {
    /// Compare the previous `facts.jsonl` with the new one; `in_store` tells whether an id
    /// still exists in the store (to tell erased from made private).
    pub fn between(old: &str, new: &str, in_store: impl Fn(&str) -> bool) -> Summary {
        let parse = |t: &str| -> BTreeMap<String, FactLine> {
            t.lines()
                .filter_map(|l| serde_json::from_str::<FactLine>(l).ok())
                .map(|f| (f.id.clone(), f))
                .collect()
        };
        let (old, new) = (parse(old), parse(new));
        let mut s = Summary::default();
        for (id, n) in &new {
            let o = old.get(id);
            match o {
                None if n.supersedes.is_some() => s.edited += 1,
                None => s.added += 1,
                Some(o) if o.pinned != n.pinned || o.private != n.private => s.flags += 1,
                Some(_) => {}
            }
            let ended = n.valid_to.is_some() && n.superseded_by.is_none();
            let was_ended = o.is_some_and(|o| o.valid_to.is_some());
            if ended && !was_ended {
                s.forgotten += 1;
            }
        }
        for (id, o) in &old {
            if new.contains_key(id) {
                continue;
            }
            if in_store(id) {
                s.made_private += 1;
            } else if o
                .superseded_by
                .as_ref()
                .is_none_or(|n| !old.contains_key(n))
            {
                // count each erased chain once, at its newest version
                s.erased += 1;
            }
        }
        s
    }

    pub fn is_empty(&self) -> bool {
        *self == Summary::default()
    }

    /// `2 added, 1 edited, 1 forgotten, 1 erased, 1 made private, 1 flag changed`, only the
    /// non-zero parts.
    pub fn text(&self) -> String {
        let mut parts = Vec::new();
        for (n, what) in [
            (self.added, "added"),
            (self.edited, "edited"),
            (self.forgotten, "forgotten"),
            (self.erased, "erased"),
            (self.made_private, "made private"),
        ] {
            if n > 0 {
                parts.push(format!("{n} {what}"));
            }
        }
        if self.flags > 0 {
            let s = if self.flags == 1 { "" } else { "s" };
            parts.push(format!("{} flag{s} changed", self.flags));
        }
        parts.join(", ")
    }
}

/// `README.md` of the backup repository.
pub fn readme(include_private: bool) -> String {
    let private = if include_private {
        "Private facts ARE included (`backup.include_private: true`). Anyone who can read this \
         repository can read them."
    } else {
        "Private facts are NOT included (set `backup.include_private: true` in settings.yaml to \
         include them). A fact is left out when it or any version in its history is private. \
         Private people (every new person) and their private interactions are left out too."
    };
    format!(
        "# Little Helper memory backup\n\
         \n\
         Written by the Little Helper daemon (`lhd`); do not edit by hand. Format version \
         {FORMAT_VERSION}.\n\
         \n\
         - `{FACTS_FILE}`: every fact, current and past (replaced or forgotten versions), one \
         JSON object per line, sorted by `id`. Keys: `id`, `text`, `kind`, `entities`, `scope`, \
         `valid_from`, `valid_to` (null while current), `recorded_at`, `source`, `confidence`, \
         `private`, `pinned`, `supersedes`, `superseded_by`. Times are RFC 3339 UTC.\n\
         - `{ENTITIES_FILE}`: every entity name with the ids of the facts about it, sorted by name.\n\
         - `{NODES_FILE}`: typed entities (person, org, topic) with aliases, emails and merges, \
         sorted by `id`.\n\
         - `{INTERACTIONS_FILE}`: meetings, conversations and messages with people, sorted by \
         `id`.\n\
         - `settings.yaml`: a copy of the daemon settings (no secrets: API keys live in the OS \
         secret store and are never exported).\n\
         \n\
         Candidates waiting for review and conversation threads are not exported.\n\
         \n\
         {private}\n\
         \n\
         Erasing a fact removes it from the next commit, but older commits still contain it; \
         rewrite the history (or recreate the repository) to remove it completely.\n\
         \n\
         Restore on a new machine: `lh restore <this repository's URL or path>`.\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::NewFact;

    const T1: &str = "2026-01-10T09:00:00.000000Z";
    const T2: &str = "2026-02-10T09:00:00.000000Z";

    fn fact(id: &str, text: &str) -> Fact {
        NewFact::manual(text, Kind::Fact)
            .with_entities(&["Б", "а"])
            .validated()
            .unwrap()
            .into_fact(id.into(), T1)
    }

    #[test]
    fn export_is_sorted_and_stable() {
        let mut a = fact("b", "Второй");
        a.confidence = 0.1 + 0.2;
        let b = fact("a", "Первый");
        let e1 = export(&[a.clone(), b.clone()], false);
        let e2 = export(&[b, a], false);
        assert_eq!(e1, e2);
        let lines: Vec<&str> = e1.facts.lines().collect();
        assert!(lines[0].starts_with(r#"{"id":"a","text":"Первый","kind":"fact""#));
        assert!(lines[1].contains(r#""confidence":0.3,"#), "{}", lines[1]);
        assert_eq!(
            e1.entities,
            "{\"name\":\"а\",\"facts\":[\"a\",\"b\"]}\n{\"name\":\"б\",\"facts\":[\"a\",\"b\"]}\n"
        );
    }

    #[test]
    fn private_chain_is_left_out() {
        let mut old = fact("1", "Старый адрес");
        old.valid_to = Some(T2.into());
        old.superseded_by = Some("2".into());
        let mut new = fact("2", "Новый адрес");
        new.supersedes = Some("1".into());
        new.private = true;
        let e = export(&[old.clone(), new.clone(), fact("3", "Открытый")], false);
        assert!(!e.facts.contains("адрес"), "{}", e.facts);
        assert_eq!((e.fact_count, e.private_excluded), (1, 2));
        let all = export(&[old, new], true);
        assert_eq!(all.fact_count, 2);
    }

    #[test]
    fn parse_round_trip_and_checks() {
        let mut old = fact("1", "A");
        old.valid_to = Some(T2.into());
        old.superseded_by = Some("2".into());
        let mut new = fact("2", "B");
        new.supersedes = Some("1".into());
        new.source = Source::Thread {
            thread_id: "t".into(),
            seq: 3,
        };
        let e = export(&[old.clone(), new.clone()], true);
        assert_eq!(parse_facts(&e.facts).unwrap(), vec![old, new.clone()]);
        let only_new = export(&[new], true);
        assert!(parse_facts(&only_new.facts).is_err(), "dangling link");
        assert!(parse_facts("{oops").is_err());
    }

    #[test]
    fn people_export_leaves_private_out() {
        use crate::people::*;
        let open = Entity {
            private: false,
            ..Entity::new(EntityKind::Org, "Сбер", T1)
        };
        let ivan = Entity::new(EntityKind::Person, "Иван", T1);
        let meet = |id: &str, people: Vec<String>, private: bool| Interaction {
            id: id.into(),
            kind: InteractionKind::Meeting,
            date: "2026-12-01".into(),
            people,
            note: String::new(),
            source: InteractionSource::Manual,
            private,
            recorded_at: T1.into(),
        };
        let ints = vec![
            meet("a", vec![open.id.clone()], false),
            meet("b", vec![ivan.id.clone()], false),
            meet("c", vec![open.id.clone()], true),
        ];
        let e = export_people(&[ivan.clone(), open.clone()], &ints, false);
        assert!(!e.nodes.contains("Иван"));
        assert_eq!(
            (e.node_count, e.interaction_count, e.private_excluded),
            (1, 1, 3)
        );
        let all = export_people(&[ivan.clone(), open.clone()], &ints, true);
        let (n, i) = parse_people(&all.nodes, &all.interactions).unwrap();
        assert_eq!((n.len(), i.len()), (2, 3));
        assert_eq!(
            export_people(&[open.clone(), ivan], &ints, true),
            all,
            "stable"
        );
    }

    #[test]
    fn summary_counts() {
        let a = fact("a", "A");
        let base = export(std::slice::from_ref(&a), false).facts;
        let mut a2 = a.clone();
        a2.valid_to = Some(T2.into());
        let b = fact("b", "B");
        let c = fact("c", "C");
        let next = export(&[a2, b, c], false).facts;
        let s = Summary::between(&base, &next, |_| true);
        assert_eq!(s.text(), "2 added, 1 forgotten");
        let s = Summary::between(&next, "", |id| id == "b");
        assert_eq!((s.erased, s.made_private), (2, 1));
        assert!(Summary::between(&next, &next, |_| true).is_empty());
    }
}
