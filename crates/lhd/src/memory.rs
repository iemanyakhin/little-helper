//! Long-term memory in the daemon (specs: memory-graph-store, memory-facts, memory-review;
//! add-memory-facts design §1–§6): the engine chosen by `memory.engine`, the review queue in
//! `lh.db`, extraction after finished turns, and retrieval (spec: memory-retrieval): the search
//! index kept in step with every write, hybrid search and the memory block of model calls.

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::StreamExt;
use lh_memory::people::Directory;
use lh_memory::search::{SearchIndex, SearchOptions};
use lh_memory::{Fact, Filter, Kind, MemoryGraph, NewFact, Source, context, extract, similarity};
use lh_models::{ChatRequest, Event, Message};
use lh_proto::{EventKind, FactSource, MemoryCandidate, MemoryFact};

use crate::settings::MemoryEngine;
use crate::store::{Clock, Store};
use crate::threads::Threads;

/// Directory of the memory stores inside the data directory.
pub const DIR: &str = "memory";

/// Directory of the search index inside the cache directory (rebuildable, not backed up).
pub const INDEX_DIR: &str = "memory-index";

/// At most this many ranked facts are considered for a memory block.
const CONTEXT_CANDIDATES: usize = 100;

/// Candidates older than this expire (spec: memory-review, "Review queue").
pub const CANDIDATE_TTL_DAYS: i64 = 30;

/// Longest wait for an extraction answer.
const EXTRACT_TIMEOUT: Duration = Duration::from_secs(120);

/// At most this many known facts go into an extraction prompt.
const MAX_KNOWN: usize = 50;

#[derive(Debug)]
pub enum MemoryError {
    NotFound(String),
    Invalid(String),
    Conflict(String),
    Internal(String),
}

impl std::fmt::Display for MemoryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MemoryError::NotFound(m)
            | MemoryError::Invalid(m)
            | MemoryError::Conflict(m)
            | MemoryError::Internal(m) => f.write_str(m),
        }
    }
}

impl From<lh_memory::Error> for MemoryError {
    fn from(e: lh_memory::Error) -> Self {
        match e {
            lh_memory::Error::NotFound(_) | lh_memory::Error::Missing(_) => {
                MemoryError::NotFound(e.to_string())
            }
            lh_memory::Error::Invalid(_) => MemoryError::Invalid(e.to_string()),
            lh_memory::Error::NotCurrent(_) => MemoryError::Conflict(e.to_string()),
            lh_memory::Error::Locked { .. } | lh_memory::Error::Store(_) => {
                MemoryError::Internal(e.to_string())
            }
        }
    }
}

impl From<crate::store::StoreError> for MemoryError {
    fn from(e: crate::store::StoreError) -> Self {
        MemoryError::Internal(e.to_string())
    }
}

pub type Result<T, E = MemoryError> = std::result::Result<T, E>;

/// Wire form of a fact.
pub fn wire(f: Fact) -> MemoryFact {
    MemoryFact {
        id: f.id,
        text: f.text,
        kind: f.kind.as_str().into(),
        entities: f.entities,
        scope: f.scope,
        valid_from: f.valid_from,
        valid_to: f.valid_to,
        recorded_at: f.recorded_at,
        source: match f.source {
            Source::Manual => FactSource::Manual,
            Source::Thread { thread_id, seq } => FactSource::Thread { thread_id, seq },
        },
        confidence: f.confidence,
        private: f.private,
        pinned: f.pinned,
        supersedes: f.supersedes,
        superseded_by: f.superseded_by,
    }
}

/// A kind given by a client or the model; `None` means `fact`.
pub fn parse_kind(k: Option<&str>) -> Result<Kind> {
    match k.map(str::trim).filter(|k| !k.is_empty()) {
        None => Ok(Kind::Fact),
        Some(k) => Kind::parse(k).ok_or_else(|| {
            MemoryError::Invalid(format!(
                "unknown kind `{k}` (expected one of: preference, fact, person, rule, other)"
            ))
        }),
    }
}

/// The opened memory: engine, search index, review queue, clock.
pub struct Memory {
    graph: Arc<dyn MemoryGraph>,
    index: Arc<SearchIndex>,
    store: Store,
    clock: Clock,
    last_us: Mutex<i64>,
    /// Signalled after every successful write (the backup task debounces on it).
    changed: Arc<tokio::sync::Notify>,
    /// Bumped after every write (project memory export follows it; spec: project-memory).
    version: Arc<tokio::sync::watch::Sender<u64>>,
}

/// Open the configured engine under `<data>/memory/`. A store held by another process fails
/// with an error naming the store and its lock.
pub fn open_graph(data_dir: &Path, engine: MemoryEngine) -> anyhow::Result<Arc<dyn MemoryGraph>> {
    let dir = data_dir.join(DIR);
    lh_platform::paths::ensure_dir(&dir)?;
    Ok(match engine {
        #[cfg(feature = "relate")]
        MemoryEngine::Relate => Arc::new(lh_memory_relate::RelateGraph::open(
            &dir.join(lh_memory_relate::FILE_NAME),
        )?),
        #[cfg(not(feature = "relate"))]
        MemoryEngine::Relate => anyhow::bail!(
            "this lhd was built without the Relate memory engine; set `memory.engine: sqlite` in settings.yaml"
        ),
        MemoryEngine::Sqlite => Arc::new(lh_memory::sqlite::SqliteGraph::open(
            &dir.join(lh_memory::sqlite::FILE_NAME),
        )?),
    })
}

/// Every fact of the store, current and past (what the search index holds).
fn all_facts(g: &dyn MemoryGraph) -> lh_memory::Result<Vec<Fact>> {
    g.list(&Filter {
        include_history: true,
        ..Filter::default()
    })
}

/// Whether `f` is a non-private fact outside the user scope about other people (spec:
/// memory-facts, "Facts about other people are person facts").
fn needs_privacy(dir: &Directory, f: &Fact) -> bool {
    f.scope != lh_memory::USER_SCOPE
        && !f.private
        && extract::third_person(dir, f.kind, &f.text, &f.entities).is_some()
}

/// The last guard before a fact is stored: a fact about other people outside the user scope
/// is private, so project memory files (in the project's git) and backups without private
/// data never carry it, whatever path wrote it (tool, API, template).
fn guard_project_fact(g: &dyn MemoryGraph, mut f: NewFact) -> lh_memory::Result<NewFact> {
    if f.scope != lh_memory::USER_SCOPE && !f.private {
        let dir = Directory::new(g.entities()?);
        if extract::third_person(&dir, f.kind, &f.text, &f.entities).is_some() {
            f.private = true;
        }
    }
    Ok(f)
}

/// Whether a model call of a thread in `project_scope` (none: unlinked thread) may see `f`.
pub fn in_scopes(f: &Fact, project_scope: Option<&str>) -> bool {
    f.scope == lh_memory::USER_SCOPE || project_scope.is_some_and(|s| f.scope == s)
}

/// A fact found by search, with its fused score.
#[derive(Debug, Clone)]
pub struct Found {
    pub fact: Fact,
    pub score: f64,
}

impl Memory {
    /// Open the memory over `graph` with its search index in `<cache>/memory-index/`; a
    /// missing, corrupt or out-of-step index is rebuilt from the store.
    pub fn open(
        graph: Arc<dyn MemoryGraph>,
        cache_dir: &Path,
        store: Store,
        clock: Clock,
    ) -> anyhow::Result<Memory> {
        let facts = all_facts(graph.as_ref())?;
        let dir = cache_dir.join(INDEX_DIR);
        let (index, rebuilt) = SearchIndex::open(&dir, &facts)?;
        if rebuilt {
            tracing::info!(facts = facts.len(), dir = %dir.display(), "memory search index rebuilt");
        }
        Ok(Memory {
            graph,
            index: Arc::new(index),
            store,
            clock,
            last_us: Mutex::new(i64::MIN),
            changed: Arc::new(tokio::sync::Notify::new()),
            version: Arc::new(tokio::sync::watch::Sender::new(0)),
        })
    }

    pub fn engine(&self) -> &'static str {
        self.graph.engine()
    }

    /// Strictly increasing instants, so a version always starts after the one it replaces.
    fn now(&self) -> String {
        let mut last = self.last_us.lock().expect("memory clock");
        let us = (self.clock)().max(last.saturating_add(1));
        *last = us;
        crate::store::format_ts(us)
    }

    /// Run `f` with the engine on the blocking pool.
    async fn call<T: Send + 'static>(
        &self,
        f: impl FnOnce(&dyn MemoryGraph) -> lh_memory::Result<T> + Send + 'static,
    ) -> Result<T> {
        let g = self.graph.clone();
        tokio::task::spawn_blocking(move || f(g.as_ref()))
            .await
            .map_err(|e| MemoryError::Internal(format!("memory task failed: {e}")))?
            .map_err(MemoryError::from)
    }

    /// Run a write on the blocking pool and index the facts it changed before returning
    /// (spec: memory-retrieval, "Index maintenance"). If indexing fails the index is rebuilt
    /// from the store; only when that fails too is the error returned.
    async fn write<T: Send + 'static>(
        &self,
        f: impl FnOnce(&dyn MemoryGraph) -> lh_memory::Result<(T, Changed)> + Send + 'static,
    ) -> Result<T> {
        let idx = self.index.clone();
        let changed = self.changed.clone();
        let version = self.version.clone();
        self.call(move |g| {
            let (out, ch) = f(g)?;
            changed.notify_one();
            version.send_modify(|v| *v += 1);
            let r = match &ch {
                Changed::Put(v) => idx.put(v),
                Changed::Removed(ids) => idx.remove(ids),
            };
            if let Err(e) = r {
                tracing::warn!("memory search index update failed, rebuilding: {e}");
                idx.rebuild(&all_facts(g)?)?;
            }
            Ok(out)
        })
        .await
    }

    /// The engine (sync reads such as the waiting-person resolver).
    pub fn graph(&self) -> Arc<dyn MemoryGraph> {
        self.graph.clone()
    }

    /// A read on the engine's blocking pool (people, change add-people-v0).
    pub async fn read<T: Send + 'static>(
        &self,
        f: impl FnOnce(&dyn MemoryGraph) -> lh_memory::Result<T> + Send + 'static,
    ) -> Result<T> {
        self.call(f).await
    }

    /// A write of entities or interactions (no fact changes, so the search index stays);
    /// the backup and project exports are told.
    pub async fn people_write<T: Send + 'static>(
        &self,
        f: impl FnOnce(&dyn MemoryGraph) -> lh_memory::Result<T> + Send + 'static,
    ) -> Result<T> {
        let changed = self.changed.clone();
        let version = self.version.clone();
        self.call(move |g| {
            let out = f(g)?;
            changed.notify_one();
            version.send_modify(|v| *v += 1);
            Ok(out)
        })
        .await
    }

    /// Every typed entity and interaction.
    pub async fn people_all(
        &self,
    ) -> Result<(
        Vec<lh_memory::people::Entity>,
        Vec<lh_memory::people::Interaction>,
    )> {
        self.call(|g| Ok((g.entities()?, g.interactions()?))).await
    }

    /// Replace every typed entity and interaction (restore from a backup).
    pub async fn replace_people(
        &self,
        entities: Vec<lh_memory::people::Entity>,
        interactions: Vec<lh_memory::people::Interaction>,
    ) -> Result<()> {
        self.people_write(move |g| {
            let old: Vec<String> = g.entities()?.into_iter().map(|e| e.id).collect();
            g.delete_entities(&old)?;
            let old: Vec<String> = g.interactions()?.into_iter().map(|i| i.id).collect();
            g.delete_interactions(&old)?;
            g.put_entities(&entities)?;
            g.put_interactions(&interactions)
        })
        .await
    }

    /// Signalled after every memory write (one stored permit when nobody waits).
    pub fn changes(&self) -> Arc<tokio::sync::Notify> {
        self.changed.clone()
    }

    /// A receiver of the write counter (bumped after every write).
    pub fn versions(&self) -> tokio::sync::watch::Receiver<u64> {
        self.version.subscribe()
    }

    /// Import facts (a cloned project's `.lh/memory/`) that the store does not have yet;
    /// returns how many were imported. Chains are imported as they are.
    pub async fn import_missing(&self, facts: Vec<Fact>) -> Result<usize> {
        self.write(move |g| {
            let mut new = Vec::new();
            for f in facts {
                if g.get(&f.id)?.is_none() {
                    new.push(f);
                }
            }
            if new.is_empty() {
                return Ok((0, Changed::Put(Vec::new())));
            }
            g.import(&new)?;
            let n = new.len();
            Ok((n, Changed::Put(new)))
        })
        .await
    }

    /// How many of `facts` the store does not have.
    pub async fn count_missing(&self, facts: Vec<Fact>) -> Result<usize> {
        self.call(move |g| {
            let mut n = 0;
            for f in &facts {
                if g.get(&f.id)?.is_none() {
                    n += 1;
                }
            }
            Ok(n)
        })
        .await
    }

    /// Every fact, current and past.
    pub async fn all(&self) -> Result<Vec<Fact>> {
        self.call(|g| all_facts(g)).await
    }

    /// Replace the whole store by `facts` (restore from a backup): erase every stored chain,
    /// import `facts` verbatim, rebuild the search index.
    pub async fn replace_all(&self, facts: Vec<Fact>) -> Result<()> {
        let idx = self.index.clone();
        let changed = self.changed.clone();
        let version = self.version.clone();
        self.call(move |g| {
            for f in all_facts(g)? {
                if g.get(&f.id)?.is_some() {
                    g.erase(&f.id)?;
                }
            }
            let r = g.import(&facts);
            idx.rebuild(&all_facts(g)?)?;
            changed.notify_one();
            version.send_modify(|v| *v += 1);
            r
        })
        .await
    }

    /// Rebuild the search index from the store; returns the number of indexed facts.
    pub async fn reindex(&self) -> Result<usize> {
        let idx = self.index.clone();
        self.call(move |g| {
            let facts = all_facts(g)?;
            idx.rebuild(&facts)?;
            Ok(facts.len())
        })
        .await
    }

    /// Hybrid search (spec: memory-retrieval, "Hybrid fact search"), facts resolved from the
    /// store, best first.
    pub async fn search(&self, query: &str, o: SearchOptions) -> Result<Vec<Found>> {
        let idx = self.index.clone();
        let q = query.to_string();
        self.call(move |g| {
            let mut out = Vec::new();
            for h in idx.search(&q, &o)? {
                if let Some(fact) = g.get(&h.id)? {
                    out.push(Found {
                        fact,
                        score: h.score,
                    });
                }
            }
            Ok(out)
        })
        .await
    }

    /// The memory block for a model call answering `query` (spec: memory-retrieval, "Context
    /// for each model call"): pinned current facts, then the best ranked current facts, within
    /// `budget` tokens; private facts only when `local`. `None` when no fact applies.
    pub async fn context(
        &self,
        query: &str,
        local: bool,
        budget: usize,
        project_scope: Option<&str>,
    ) -> Result<Option<context::Block>> {
        let o = SearchOptions {
            limit: CONTEXT_CANDIDATES,
            include_history: false,
            include_private: local,
        };
        let pinned_ids = self.index.pinned(&o);
        let ranked = self.search(query, o).await?;
        let pinned = self
            .call(move |g| {
                let mut v = Vec::new();
                for id in pinned_ids {
                    if let Some(f) = g.get(&id)? {
                        v.push(f);
                    }
                }
                Ok(v)
            })
            .await?;
        // the store has the last word on privacy and validity; only the user scope and the
        // thread's project scope are seen, project facts first (spec: project-memory,
        // "Retrieval scope order")
        let ok = |f: &Fact| f.is_current() && (local || !f.private) && in_scopes(f, project_scope);
        let first = |f: &Fact| project_scope.is_some_and(|s| f.scope == s);
        let mut pinned: Vec<Fact> = pinned.into_iter().filter(|f| ok(f)).collect();
        pinned.sort_by_key(|f| !first(f));
        let mut ranked: Vec<Fact> = ranked
            .into_iter()
            .map(|h| h.fact)
            .filter(|f| ok(f))
            .collect();
        ranked.sort_by_key(|f| !first(f)); // stable: search order within each group
        Ok(context::build(&pinned, &ranked, budget))
    }

    /// Synchronous read (approval descriptions are prepared synchronously).
    pub fn get_now(&self, id: &str) -> Result<Option<Fact>> {
        Ok(self.graph.get(id)?)
    }

    pub async fn list(&self, filter: Filter) -> Result<Vec<Fact>> {
        self.call(move |g| g.list(&filter)).await
    }

    pub async fn get(&self, id: &str) -> Result<Fact> {
        let id = id.to_string();
        self.call(move |g| g.get(&id)?.ok_or(lh_memory::Error::NotFound(id)))
            .await
    }

    pub async fn history(&self, id: &str) -> Result<Vec<Fact>> {
        let id = id.to_string();
        self.call(move |g| g.history(&id)).await
    }

    pub async fn add(&self, f: NewFact) -> Result<Fact> {
        let now = self.now();
        self.write(move |g| {
            let f = g.add(guard_project_fact(g, f)?, &now)?;
            Ok((f.clone(), Changed::Put(vec![f])))
        })
        .await
    }

    /// The people directory (typed entities) as it is now.
    pub async fn directory(&self) -> Result<Directory> {
        self.call(|g| Ok(Directory::new(g.entities()?))).await
    }

    /// Facts outside the user scope (project memory) about other people that are not private,
    /// current and past versions (change fix-acceptance-2026-12-03, `lh memory
    /// privatize-people`). With `apply` they are marked private, so the project export
    /// (`.lh/memory/`) and a backup without private data leave them out; else nothing changes.
    pub async fn privatize_people(&self, apply: bool) -> Result<Vec<Fact>> {
        let found = self
            .call(|g| {
                let dir = Directory::new(g.entities()?);
                Ok(all_facts(g)?
                    .into_iter()
                    .filter(|f| needs_privacy(&dir, f))
                    .collect::<Vec<_>>())
            })
            .await?;
        if !apply || found.is_empty() {
            return Ok(found);
        }
        let ids: Vec<String> = found.iter().map(|f| f.id.clone()).collect();
        self.write(move |g| {
            let mut changed = Vec::new();
            for id in &ids {
                changed.push(g.set_flags(id, None, Some(true))?);
            }
            Ok((changed.clone(), Changed::Put(changed)))
        })
        .await
    }

    /// Replace a current fact by a new version.
    async fn supersede(&self, old: String, new: NewFact) -> Result<Fact> {
        let now = self.now();
        self.write(move |g| {
            let f = g.supersede(&old, guard_project_fact(g, new)?, &now)?;
            let mut v = vec![f.clone()];
            v.extend(g.get(&old)?);
            Ok((f, Changed::Put(v)))
        })
        .await
    }

    /// A new version of a current fact; absent fields keep their value.
    pub async fn edit(
        &self,
        id: &str,
        text: Option<String>,
        kind: Option<Kind>,
        entities: Option<Vec<String>>,
    ) -> Result<Fact> {
        let old = self.get(id).await?;
        let new = NewFact {
            text: text.unwrap_or(old.text),
            kind: kind.unwrap_or(old.kind),
            entities: entities.unwrap_or(old.entities),
            source: Source::Manual,
            confidence: 1.0,
            private: old.private,
            pinned: old.pinned,
            scope: old.scope,
        };
        self.supersede(id.to_string(), new).await
    }

    pub async fn forget(&self, id: &str) -> Result<Fact> {
        let now = self.now();
        let id = id.to_string();
        self.write(move |g| {
            let f = g.end(&id, &now)?;
            Ok((f.clone(), Changed::Put(vec![f])))
        })
        .await
    }

    pub async fn erase(&self, id: &str) -> Result<()> {
        let id = id.to_string();
        self.write(move |g| {
            let chain = g.history(&id)?;
            g.erase(&id)?;
            Ok((
                (),
                Changed::Removed(chain.into_iter().map(|f| f.id).collect()),
            ))
        })
        .await
    }

    pub async fn set_flags(
        &self,
        id: &str,
        pinned: Option<bool>,
        private: Option<bool>,
    ) -> Result<Fact> {
        let id = id.to_string();
        self.write(move |g| {
            let f = g.set_flags(&id, pinned, private)?;
            Ok((f.clone(), Changed::Put(vec![f])))
        })
        .await
    }

    /// Drop candidates older than [`CANDIDATE_TTL_DAYS`].
    pub async fn expire_candidates(&self) -> Result<usize> {
        let us = (self.clock)() - CANDIDATE_TTL_DAYS * 86_400 * 1_000_000;
        let before = crate::store::format_ts(us);
        Ok(self
            .store
            .call(move |db| db.expire_candidates(&before))
            .await?)
    }

    /// Pending candidates (expired ones removed first), with the text of the fact each would
    /// replace.
    pub async fn candidates(&self) -> Result<Vec<MemoryCandidate>> {
        let n = self.expire_candidates().await?;
        if n > 0 {
            tracing::info!(
                candidates = n,
                "expired memory candidates older than 30 days"
            );
        }
        let mut list = self.store.call(|db| db.list_candidates()).await?;
        for c in &mut list {
            if let Some(id) = c.replaces.clone() {
                c.replaces_text = self.get(&id).await.ok().map(|f| f.text);
            }
        }
        Ok(list)
    }

    /// Accept a candidate, optionally with edited text: a new fact, or a new version of the
    /// fact it replaces when that fact is still current. The candidate is removed.
    pub async fn accept(&self, id: &str, text: Option<String>) -> Result<Fact> {
        let cid = id.to_string();
        let c = self
            .store
            .call(move |db| db.get_candidate(&cid))
            .await?
            .ok_or_else(|| MemoryError::NotFound(format!("candidate {id} not found")))?;
        let text = text
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or(c.text.clone());
        let source = match c.source.clone() {
            FactSource::Thread { thread_id, seq } => Source::Thread { thread_id, seq },
            // Accepted by the user: lh-memory has no external source kind (design deviation 1).
            FactSource::Manual | FactSource::Mcp { .. } => Source::Manual,
        };
        let new = NewFact {
            text,
            kind: parse_kind(Some(&c.kind)).unwrap_or(Kind::Other),
            entities: c.entities.clone(),
            source,
            confidence: 1.0,
            private: c.private,
            pinned: false,
            scope: lh_memory::USER_SCOPE.into(),
        };
        let replace = match &c.replaces {
            Some(r) => self.get(r).await.ok().filter(|f| f.is_current()),
            None => None,
        };
        let fact = match replace {
            Some(old) => self.supersede(old.id, new).await?,
            None => self.add(new).await?,
        };
        let cid = id.to_string();
        self.store.call(move |db| db.delete_candidate(&cid)).await?;
        Ok(fact)
    }

    pub async fn reject(&self, id: &str) -> Result<()> {
        let cid = id.to_string();
        if self.store.call(move |db| db.delete_candidate(&cid)).await? {
            Ok(())
        } else {
            Err(MemoryError::NotFound(format!("candidate {id} not found")))
        }
    }

    /// Queue a fact proposed by an external agent as a candidate (spec: memory-mcp-server,
    /// "Proposals only as candidates"). Never touches the store of facts.
    pub async fn propose_external(
        &self,
        text: &str,
        kind: Kind,
        entities: Vec<String>,
        source: FactSource,
    ) -> Result<MemoryCandidate> {
        let text = text.trim().to_string();
        if text.is_empty() {
            return Err(MemoryError::Invalid("`text` must not be empty".into()));
        }
        let c = MemoryCandidate {
            id: lh_memory::new_id(),
            text,
            kind: kind.as_str().into(),
            entities,
            private: false,
            source,
            replaces: None,
            replaces_text: None,
            created_at: String::new(),
        };
        Ok(self.store.call(move |db| db.insert_candidate(&c)).await?)
    }

    /// Queue reviewed drafts as candidates from `source`.
    pub async fn propose(
        &self,
        drafts: Vec<extract::Draft>,
        thread_id: &str,
        seq: u64,
    ) -> Result<Vec<MemoryCandidate>> {
        let mut out = Vec::new();
        for d in drafts {
            let c = MemoryCandidate {
                id: lh_memory::new_id(),
                text: d.text,
                kind: d.kind.as_str().into(),
                entities: d.entities,
                private: d.private,
                source: FactSource::Thread {
                    thread_id: thread_id.to_string(),
                    seq,
                },
                replaces: d.replaces,
                replaces_text: None,
                created_at: String::new(),
            };
            out.push(self.store.call(move |db| db.insert_candidate(&c)).await?);
        }
        Ok(out)
    }
}

/// Facts a write changed, for the search index.
enum Changed {
    /// New or changed facts.
    Put(Vec<Fact>),
    /// Erased fact ids.
    Removed(Vec<String>),
}

/// What extraction needs from a finished turn.
pub struct FinishedTurn {
    pub thread_id: String,
    pub turn_id: String,
    pub user_seq: u64,
    /// The model that ran the turn.
    pub model: String,
}

/// The extraction model for the current settings, or `None` when extraction is off or no
/// model is configured.
pub fn extraction_model(threads: &Threads) -> Option<String> {
    let s = threads.settings().current();
    if !s.memory.extract {
        return None;
    }
    s.memory
        .extract_model
        .or(s.default_model)
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
}

/// Ask the extraction model for durable facts in a finished turn and queue the reviewed
/// candidates (design §5). Failures are logged and never affect the turn.
pub async fn extract_after_turn(threads: Arc<Threads>, turn: FinishedTurn) {
    if let Err(e) = extract_inner(&threads, &turn).await {
        tracing::warn!(thread = %turn.thread_id, turn = %turn.turn_id, "memory extraction failed: {e}");
    }
}

async fn extract_inner(threads: &Arc<Threads>, turn: &FinishedTurn) -> Result<(), String> {
    let Some(model) = extraction_model(threads) else {
        return Ok(());
    };
    let models = threads.models();
    let local = models.is_local(&model);
    if models.is_local(&turn.model) && !local {
        // The turn stayed on this machine; its content does not go to a cloud model.
        tracing::info!(thread = %turn.thread_id, extract_model = %model, "memory extraction skipped: the turn ran on a local model and the extraction model is not local");
        return Ok(());
    }
    let events = threads
        .events_after(&turn.thread_id, 0)
        .await
        .map_err(|e| e.to_string())?;
    let (user, assistant) = turn_text(&events, &turn.turn_id, turn.user_seq);
    if user.is_empty() {
        return Ok(());
    }
    let memory = threads.memory();
    let current = memory
        .list(Filter::default())
        .await
        .map_err(|e| e.to_string())?;
    let all_text = format!("{}\n{assistant}", user.join("\n"));
    let known: Vec<Fact> = relevant(&current, &all_text)
        .into_iter()
        // Private facts never go to a cloud model (spec: memory-facts).
        .filter(|f| local || !f.private)
        .take(MAX_KNOWN)
        .collect();
    let req = ChatRequest {
        model: model.clone(),
        // every model call carries the "now" line (spec: temporal, "Now context")
        system: Some(format!(
            "{}\n\n{}",
            extract::SYSTEM,
            threads.time().context_block("").await
        )),
        messages: vec![Message::user(&extract::input(&user, &assistant, &known))],
        response_schema: Some(extract::schema()),
        ..ChatRequest::default()
    };
    let answer = tokio::time::timeout(EXTRACT_TIMEOUT, collect(models.stream(req)))
        .await
        .map_err(|_| format!("no answer from {model} within {EXTRACT_TIMEOUT:?}"))??;
    let proposed = extract::parse(&answer)?;
    let pending: Vec<String> = memory
        .candidates()
        .await
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|c| c.text)
        .collect();
    let dir = memory.directory().await.map_err(|e| e.to_string())?;
    // facts about other people become private person facts (fix-acceptance-2026-12-03)
    let drafts = extract::route_people(
        extract::review(proposed, &current, &pending),
        &dir,
        &current,
    );
    let n = drafts.len();
    memory
        .propose(drafts, &turn.thread_id, turn.user_seq)
        .await
        .map_err(|e| e.to_string())?;
    if n > 0 {
        tracing::info!(thread = %turn.thread_id, candidates = n, "memory candidates queued for review");
    }
    Ok(())
}

/// The final text of one model call, or its error.
async fn collect(mut s: futures::stream::BoxStream<'static, Event>) -> Result<String, String> {
    let mut text = String::new();
    while let Some(ev) = s.next().await {
        match ev {
            Event::TextDelta(t) => text.push_str(&t),
            Event::Done(_) => return Ok(text),
            Event::Error(e) => return Err(format!("{}: {}", e.kind.as_str(), e.message)),
            _ => {}
        }
    }
    Err("model stream ended without a result".into())
}

/// The user messages (the turn's own and those steered into it) and the final assistant text
/// of a turn.
pub fn turn_text(
    events: &[lh_proto::ThreadEvent],
    turn_id: &str,
    user_seq: u64,
) -> (Vec<String>, String) {
    let mut seqs = vec![user_seq];
    let mut assistant = Vec::new();
    for e in events {
        match &e.kind {
            EventKind::SteerApplied {
                turn_id: t,
                user_seq,
            } if t == turn_id => seqs.push(*user_seq),
            EventKind::AssistantMessage {
                turn_id: t,
                text,
                partial: false,
            } if t == turn_id && !text.is_empty() => assistant.push(text.clone()),
            _ => {}
        }
    }
    let user = seqs
        .iter()
        .filter_map(|s| {
            events.iter().find_map(|e| match &e.kind {
                EventKind::UserMessage { text, .. } if e.seq == *s => Some(text.clone()),
                _ => None,
            })
        })
        .collect();
    (user, assistant.join("\n"))
}

/// Current facts ordered for an extraction prompt: related to `text` first (an entity is
/// mentioned, or the fact text is similar to a line of it), then pinned, then the newest. The
/// caller cuts the list; with a small memory every fact fits, so the extractor can see the fact
/// a new statement replaces even when they share no words ("живу в Казани" vs "Живёт в
/// Москве").
pub fn relevant(current: &[Fact], text: &str) -> Vec<Fact> {
    let (mut near, rest): (Vec<Fact>, Vec<Fact>) =
        current.iter().cloned().partition(|f| related(f, text));
    near.sort_by_key(|f| !f.pinned);
    let mut rest = rest;
    rest.sort_by_key(|f| !f.pinned);
    near.extend(rest);
    near
}

fn related(f: &Fact, text: &str) -> bool {
    f.entities.iter().any(|e| similarity::mentions(text, e))
        || text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .any(|l| similarity::similarity(&f.text, l) >= similarity::CONFLICT_MIN)
}
