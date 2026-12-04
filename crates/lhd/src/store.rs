//! SQLite thread journal (spec: threads; design §1–§3).
//!
//! `lh.db` in the data directory, WAL mode, migrations embedded and tracked by `user_version`.
//! One writer connection and one reader connection, each behind a mutex and used only on the
//! blocking pool ([`Store`] methods are async wrappers around [`Db`]).

use std::path::Path;
use std::sync::{Arc, Mutex};

use lh_proto::{
    EventKind, FactSource, McpAccess, MemoryCandidate, Thread, ThreadEvent, ThreadQuery,
    ThreadStatus,
};
use rusqlite::{Connection, OptionalExtension, params};

pub mod brief;
pub mod calendar;
pub mod goals;
mod inbox;
pub mod insights;
pub mod people;
pub mod plan;
pub mod reminders;
pub mod review;
pub mod tasks;
pub mod telegram;
pub mod undo;
pub mod workspaces;

/// File name of the database in the data directory.
pub const DB_FILE: &str = "lh.db";

/// Ordered migrations; migration `i` brings the schema to `user_version = i + 1`.
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_threads.sql"),
    include_str!("../migrations/0002_memory_candidates.sql"),
    include_str!("../migrations/0003_mcp.sql"),
    include_str!("../migrations/0004_inbox.sql"),
    include_str!("../migrations/0005_tasks_clarify.sql"),
    include_str!("../migrations/0006_tasks_lists.sql"),
    include_str!("../migrations/0007_calendar.sql"),
    include_str!("../migrations/0008_brief.sql"),
    include_str!("../migrations/0009_telegram.sql"),
    include_str!("../migrations/0010_thread_project.sql"),
    include_str!("../migrations/0011_goals.sql"),
    include_str!("../migrations/0012_reviews.sql"),
    include_str!("../migrations/0013_reminders.sql"),
    include_str!("../migrations/0014_workspaces.sql"),
    include_str!("../migrations/0015_people.sql"),
    include_str!("../migrations/0016_thread_organization.sql"),
    include_str!("../migrations/0017_undo.sql"),
    include_str!("../migrations/0018_people_trash.sql"),
    include_str!("../migrations/0019_plan.sql"),
];

/// MCP access log entries older than this are deleted (spec: memory-mcp-server, "Access log").
pub const MCP_LOG_DAYS: i64 = 90;

/// Title length taken from the first user message.
pub const TITLE_CHARS: usize = 60;

/// Time source in microseconds since the Unix epoch (injected in tests).
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

pub fn system_clock() -> Clock {
    Arc::new(|| jiff::Timestamp::now().as_microsecond())
}

#[derive(Debug)]
pub enum StoreError {
    NotFound(String),
    Db(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::NotFound(id) => write!(f, "thread {id} not found"),
            StoreError::Db(m) => write!(f, "database error: {m}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        StoreError::Db(e.to_string())
    }
}

pub type Result<T, E = StoreError> = std::result::Result<T, E>;

/// A turn row that was running when the daemon stopped.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenTurn {
    pub id: String,
    pub thread_id: String,
}

/// Synchronous database access. Not shared across threads by itself; see [`Store`].
pub struct Db {
    writer: Mutex<Connection>,
    reader: Mutex<Connection>,
    clock: Clock,
    last_us: Mutex<i64>,
    /// Name → person entity id for waiting items (change add-people-v0), set once by lhd.
    person_resolver: std::sync::OnceLock<PersonResolver>,
}

/// Resolves a `waiting_on` name to exactly one person entity id.
pub type PersonResolver = Box<dyn Fn(&str) -> Option<String> + Send + Sync>;

fn open_conn(path: &Path) -> Result<Connection> {
    let c = Connection::open(path)?;
    c.busy_timeout(std::time::Duration::from_secs(5))?;
    c.pragma_update(None, "journal_mode", "WAL")?;
    c.pragma_update(None, "synchronous", "NORMAL")?;
    c.pragma_update(None, "foreign_keys", "ON")?;
    Ok(c)
}

fn migrate(c: &mut Connection) -> Result<()> {
    let version: i64 = c.pragma_query_value(None, "user_version", |r| r.get(0))?;
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(version.max(0) as usize) {
        let tx = c.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (i + 1) as i64)?;
        tx.commit()?;
    }
    Ok(())
}

/// RFC 3339 UTC with fixed microsecond precision, so strings sort like instants.
pub fn format_ts(us: i64) -> String {
    match jiff::Timestamp::from_microsecond(us) {
        Ok(t) => t.strftime("%Y-%m-%dT%H:%M:%S%.6fZ").to_string(),
        Err(_) => String::from("1970-01-01T00:00:00.000000Z"),
    }
}

fn row_thread(r: &rusqlite::Row<'_>) -> rusqlite::Result<Thread> {
    let status: String = r.get(2)?;
    Ok(Thread {
        id: r.get(0)?,
        title: r.get(1)?,
        status: ThreadStatus::parse(&status).unwrap_or(ThreadStatus::Idle),
        created_at: r.get(3)?,
        updated_at: r.get(4)?,
        project_id: r.get(5)?,
        project: r.get(6)?,
        model: r.get(7)?,
        workspace_id: r.get(8)?,
        workspace: r.get(9)?,
        pinned: r.get(10)?,
        archived_at: r.get(11)?,
        deleted_at: r.get(12)?,
        source: r.get(13)?,
        last_model: r.get(14)?,
        snippet: None,
    })
}

fn row_event(r: &rusqlite::Row<'_>) -> rusqlite::Result<ThreadEvent> {
    let payload: String = r.get(2)?;
    let kind: EventKind = serde_json::from_str(&payload).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(2, rusqlite::types::Type::Text, Box::new(e))
    })?;
    Ok(ThreadEvent {
        seq: r.get::<_, i64>(0)? as u64,
        ts: r.get(1)?,
        kind,
    })
}

/// Thread columns (aliased `t`) with the linked project's outcome (`p`).
const THREAD_COLS: &str = "t.id, t.title, t.status, t.created_at, t.updated_at, t.project_id, p.outcome, t.model, \
     t.workspace_id, w.name, t.pinned, t.archived_at, t.deleted_at, t.source, \
     (SELECT u.model FROM turns u WHERE u.thread_id = t.id ORDER BY u.started_at DESC LIMIT 1)";

/// `FROM` clause matching [`THREAD_COLS`].
const THREAD_FROM: &str = "threads t LEFT JOIN task_projects p ON p.id = t.project_id \
     LEFT JOIN workspaces w ON w.id = t.workspace_id";

const CANDIDATE_COLS: &str =
    "id, text, kind, entities, private, thread_id, seq, replaces, created_at, mcp_client";

fn row_candidate(r: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryCandidate> {
    let entities: String = r.get(3)?;
    let thread_id: String = r.get(5)?;
    let mcp_client: Option<String> = r.get(9)?;
    Ok(MemoryCandidate {
        id: r.get(0)?,
        text: r.get(1)?,
        kind: r.get(2)?,
        entities: serde_json::from_str(&entities).unwrap_or_default(),
        private: r.get(4)?,
        source: match mcp_client {
            Some(client) => FactSource::Mcp { client },
            None => FactSource::Thread {
                thread_id,
                seq: r.get::<_, i64>(6)? as u64,
            },
        },
        replaces: r.get(7)?,
        replaces_text: None,
        created_at: r.get(8)?,
    })
}

/// Lowercase with `ё` folded to `е`, for search.
pub fn fold(s: &str) -> String {
    s.to_lowercase().replace('ё', "е")
}

/// The folded words of a search query.
fn search_words(q: &str) -> Vec<String> {
    fold(q).split_whitespace().map(String::from).collect()
}

/// Characters shown around a search match.
const SNIPPET_CHARS: usize = 80;

/// A short piece of `text` around the first of `words` it contains, on one line.
fn snippet(text: &str, words: &[String]) -> String {
    let flat: Vec<char> = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .collect();
    let folded: Vec<char> = flat
        .iter()
        .map(|c| fold(&c.to_string()).chars().next().unwrap_or(*c))
        .collect();
    let hay: String = folded.iter().collect();
    let at = words
        .iter()
        .filter_map(|w| hay.find(w.as_str()).map(|b| hay[..b].chars().count()))
        .min()
        .unwrap_or(0);
    let start = at.saturating_sub(SNIPPET_CHARS / 4);
    let end = (start + SNIPPET_CHARS).min(flat.len());
    let mut out: String = flat[start..end].iter().collect();
    if start > 0 {
        out.insert(0, '…');
    }
    if end < flat.len() {
        out.push('…');
    }
    out
}

impl Db {
    /// Open (creating if needed) the database file and run pending migrations.
    pub fn open(path: &Path, clock: Clock) -> Result<Db> {
        let mut writer = open_conn(path)?;
        migrate(&mut writer)?;
        let reader = open_conn(path)?;
        Ok(Db {
            writer: Mutex::new(writer),
            reader: Mutex::new(reader),
            clock,
            last_us: Mutex::new(i64::MIN),
            person_resolver: std::sync::OnceLock::new(),
        })
    }

    /// Install the waiting-person resolver (the first call wins).
    pub fn set_person_resolver(&self, r: PersonResolver) {
        let _ = self.person_resolver.set(r);
    }

    /// The person id `name` resolves to, when a resolver is installed and the match is unique.
    pub fn resolve_person(&self, name: &str) -> Option<String> {
        self.person_resolver.get().and_then(|r| r(name))
    }

    /// Strictly increasing timestamps, so ordering by time never ties within this process.
    fn now(&self) -> String {
        let mut last = self.last_us.lock().expect("clock");
        let us = (self.clock)().max(last.saturating_add(1));
        *last = us;
        format_ts(us)
    }

    fn w(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.writer.lock().expect("db writer")
    }

    fn r(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.reader.lock().expect("db reader")
    }

    pub fn create_thread(&self, title: Option<&str>) -> Result<Thread> {
        let id = uuid::Uuid::now_v7().to_string();
        let now = self.now();
        let title = title.map(str::trim).filter(|t| !t.is_empty());
        self.w().execute(
            "INSERT INTO threads (id, title, status, created_at, updated_at) VALUES (?1, ?2, 'idle', ?3, ?3)",
            params![id, title, now],
        )?;
        Ok(Thread {
            id,
            title: title.map(String::from),
            status: ThreadStatus::Idle,
            created_at: now.clone(),
            updated_at: now,
            project_id: None,
            project: None,
            model: None,
            workspace_id: None,
            workspace: None,
            pinned: false,
            archived_at: None,
            deleted_at: None,
            source: None,
            last_model: None,
            snippet: None,
        })
    }

    pub fn get_thread(&self, id: &str) -> Result<Thread> {
        self.r()
            .query_row(
                &format!("SELECT {THREAD_COLS} FROM {THREAD_FROM} WHERE t.id = ?1"),
                [id],
                row_thread,
            )
            .optional()?
            .ok_or_else(|| StoreError::NotFound(id.to_string()))
    }

    /// Threads that are neither archived nor deleted, by last update, newest first.
    pub fn list_threads(&self) -> Result<Vec<Thread>> {
        self.query_threads(&ThreadQuery::default())
    }

    /// Threads matching `q` (spec: thread-organization, "Listing with filters"), pinned
    /// first, then by last update, newest first.
    pub fn query_threads(&self, q: &ThreadQuery) -> Result<Vec<Thread>> {
        let mut cond = vec![if q.deleted {
            "t.deleted_at IS NOT NULL"
        } else {
            "t.deleted_at IS NULL"
        }];
        if !q.deleted {
            cond.push(if q.archived {
                "t.archived_at IS NOT NULL"
            } else {
                "t.archived_at IS NULL"
            });
        }
        let project = q
            .project
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty());
        match project {
            Some(lh_proto::NO_PROJECT) => cond.push("t.workspace_id IS NULL AND ?1 IS NULL"),
            Some(_) => cond.push("t.workspace_id = ?1"),
            None => cond.push("?1 IS NULL"),
        }
        let words = search_words(q.q.as_deref().unwrap_or(""));
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT {THREAD_COLS} FROM {THREAD_FROM} WHERE {} \
             ORDER BY t.pinned DESC, t.updated_at DESC, t.id DESC",
            cond.join(" AND ")
        ))?;
        let arg = project.filter(|p| *p != lh_proto::NO_PROJECT);
        let rows = st.query_map([arg], row_thread)?;
        let threads: Vec<Thread> = rows.collect::<rusqlite::Result<_>>()?;
        if words.is_empty() {
            return Ok(threads);
        }
        // Messages of the candidate threads, read once (SQL LIKE does not fold Cyrillic case).
        let mut texts: std::collections::HashMap<String, Vec<String>> = Default::default();
        let mut ev = c.prepare(
            "SELECT thread_id, payload FROM events \
             WHERE type IN ('user_message', 'assistant_message') ORDER BY thread_id, seq",
        )?;
        let rows = ev.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (id, payload) = row?;
            let text = match serde_json::from_str::<EventKind>(&payload) {
                Ok(EventKind::UserMessage { text, .. }) => text,
                Ok(EventKind::AssistantMessage { text, .. }) => text,
                _ => continue,
            };
            texts.entry(id).or_default().push(text);
        }
        Ok(threads
            .into_iter()
            .filter_map(|mut t| {
                let msgs = texts.get(&t.id).map(Vec::as_slice).unwrap_or(&[]);
                let title = fold(t.title.as_deref().unwrap_or(""));
                let folded: Vec<String> = msgs.iter().map(|m| fold(m)).collect();
                let all = words.iter().all(|w| {
                    title.contains(w.as_str()) || folded.iter().any(|m| m.contains(w.as_str()))
                });
                if !all {
                    return None;
                }
                t.snippet = msgs
                    .iter()
                    .zip(&folded)
                    .find(|(_, f)| words.iter().any(|w| f.contains(w.as_str())))
                    .map(|(m, _)| snippet(m, &words));
                Some(t)
            })
            .collect())
    }

    /// Rename (spec: thread-organization, "Rename"); `title` is trimmed and non-empty.
    pub fn set_thread_title(&self, thread_id: &str, title: &str) -> Result<()> {
        self.update_thread(thread_id, "title = ?2", params![thread_id, title])
    }

    pub fn set_thread_pinned(&self, thread_id: &str, pinned: bool) -> Result<()> {
        self.update_thread(thread_id, "pinned = ?2", params![thread_id, pinned])
    }

    /// Archive (also unpins) or bring back from the archive.
    pub fn set_thread_archived(&self, thread_id: &str, archived: bool) -> Result<()> {
        if archived {
            let now = self.now();
            self.update_thread(
                thread_id,
                "archived_at = COALESCE(archived_at, ?2), pinned = 0",
                params![thread_id, now],
            )
        } else {
            self.update_thread(thread_id, "archived_at = NULL", params![thread_id])
        }
    }

    /// Soft delete: the thread leaves every list until restored or purged. Returns the
    /// deletion time (unchanged when already deleted).
    pub fn delete_thread(&self, thread_id: &str) -> Result<String> {
        let now = self.now();
        self.update_thread(
            thread_id,
            "deleted_at = COALESCE(deleted_at, ?2)",
            params![thread_id, now],
        )?;
        Ok(self.get_thread(thread_id)?.deleted_at.unwrap_or(now))
    }

    /// Undo a soft delete.
    pub fn restore_thread(&self, thread_id: &str) -> Result<()> {
        self.update_thread(thread_id, "deleted_at = NULL", params![thread_id])
    }

    /// Remove threads deleted more than `age_us` microseconds ago with their journal and
    /// turns. Returns their ids.
    pub fn purge_deleted(&self, age_us: i64) -> Result<Vec<String>> {
        let cutoff = format_ts((self.clock)() - age_us);
        let cutoff = cutoff.as_str();
        let mut c = self.w();
        let tx = c.transaction()?;
        let ids: Vec<String> = {
            let mut st = tx.prepare(
                "SELECT id FROM threads WHERE deleted_at IS NOT NULL AND deleted_at < ?1",
            )?;
            let rows = st.query_map([cutoff], |r| r.get(0))?;
            rows.collect::<rusqlite::Result<_>>()?
        };
        for id in &ids {
            tx.execute("DELETE FROM events WHERE thread_id = ?1", [id])?;
            tx.execute("DELETE FROM turns WHERE thread_id = ?1", [id])?;
            tx.execute("DELETE FROM threads WHERE id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(ids)
    }

    fn update_thread(&self, thread_id: &str, set: &str, p: &[&dyn rusqlite::ToSql]) -> Result<()> {
        let n = self
            .w()
            .execute(&format!("UPDATE threads SET {set} WHERE id = ?1"), p)?;
        if n == 0 {
            return Err(StoreError::NotFound(thread_id.to_string()));
        }
        Ok(())
    }

    /// Append an event with the next per-thread seq; bumps `updated_at` and sets the default
    /// title from the first user message.
    pub fn append(&self, thread_id: &str, kind: &EventKind) -> Result<ThreadEvent> {
        let ts = self.now();
        let payload = serde_json::to_string(kind).map_err(|e| StoreError::Db(e.to_string()))?;
        let mut c = self.w();
        let tx = c.transaction()?;
        let exists: Option<String> = tx
            .query_row("SELECT id FROM threads WHERE id = ?1", [thread_id], |r| {
                r.get(0)
            })
            .optional()?;
        if exists.is_none() {
            return Err(StoreError::NotFound(thread_id.to_string()));
        }
        let seq: i64 = tx.query_row(
            "SELECT COALESCE(MAX(seq), 0) + 1 FROM events WHERE thread_id = ?1",
            [thread_id],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT INTO events (thread_id, seq, ts, type, payload) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![thread_id, seq, ts, kind.type_name(), payload],
        )?;
        tx.execute(
            "UPDATE threads SET updated_at = ?2 WHERE id = ?1",
            params![thread_id, ts],
        )?;
        if let EventKind::UserMessage { text, .. } = kind {
            let title: String = text.trim().chars().take(TITLE_CHARS).collect();
            tx.execute(
                "UPDATE threads SET title = ?2 WHERE id = ?1 AND title IS NULL",
                params![thread_id, title],
            )?;
            // writing in an archived thread brings it back (spec: thread-organization)
            tx.execute(
                "UPDATE threads SET archived_at = NULL WHERE id = ?1",
                [thread_id],
            )?;
        }
        tx.commit()?;
        Ok(ThreadEvent {
            seq: seq as u64,
            ts,
            kind: kind.clone(),
        })
    }

    /// Committed events with seq > `after`, in order.
    pub fn events_after(&self, thread_id: &str, after: u64) -> Result<Vec<ThreadEvent>> {
        let c = self.r();
        let exists: Option<String> = c
            .query_row("SELECT id FROM threads WHERE id = ?1", [thread_id], |r| {
                r.get(0)
            })
            .optional()?;
        if exists.is_none() {
            return Err(StoreError::NotFound(thread_id.to_string()));
        }
        let mut st = c.prepare(
            "SELECT seq, ts, payload FROM events WHERE thread_id = ?1 AND seq > ?2 ORDER BY seq",
        )?;
        let rows = st.query_map(params![thread_id, after as i64], row_event)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Link the thread to a task project (`None` unlinks). `Ok(false)` when the project
    /// does not exist.
    pub fn set_thread_project(&self, thread_id: &str, project_id: Option<&str>) -> Result<bool> {
        let c = self.w();
        if let Some(p) = project_id {
            let found: Option<String> = c
                .query_row("SELECT id FROM task_projects WHERE id = ?1", [p], |r| {
                    r.get(0)
                })
                .optional()?;
            if found.is_none() {
                return Ok(false);
            }
        }
        let n = c.execute(
            "UPDATE threads SET project_id = ?2 WHERE id = ?1",
            params![thread_id, project_id],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound(thread_id.to_string()));
        }
        Ok(true)
    }

    /// Set the thread's model (`None` clears it).
    pub fn set_thread_model(&self, thread_id: &str, model: Option<&str>) -> Result<()> {
        let n = self.w().execute(
            "UPDATE threads SET model = ?2 WHERE id = ?1",
            params![thread_id, model],
        )?;
        if n == 0 {
            return Err(StoreError::NotFound(thread_id.to_string()));
        }
        Ok(())
    }

    pub fn set_status(&self, thread_id: &str, status: ThreadStatus) -> Result<()> {
        self.w().execute(
            "UPDATE threads SET status = ?2 WHERE id = ?1",
            params![thread_id, status.as_str()],
        )?;
        Ok(())
    }

    pub fn insert_turn(&self, id: &str, thread_id: &str, model: &str, user_seq: u64) -> Result<()> {
        let now = self.now();
        self.w().execute(
            "INSERT INTO turns (id, thread_id, status, model, user_seq, started_at) VALUES (?1, ?2, 'running', ?3, ?4, ?5)",
            params![id, thread_id, model, user_seq as i64, now],
        )?;
        Ok(())
    }

    /// Close a turn row with `status` (`finished`, `failed`, `stopped`).
    pub fn finish_turn(&self, id: &str, status: &str) -> Result<()> {
        let now = self.now();
        self.w().execute(
            "UPDATE turns SET status = ?2, finished_at = ?3 WHERE id = ?1",
            params![id, status, now],
        )?;
        Ok(())
    }

    pub fn running_turns(&self) -> Result<Vec<OpenTurn>> {
        let c = self.r();
        let mut st =
            c.prepare("SELECT id, thread_id FROM turns WHERE status = 'running' ORDER BY id")?;
        let rows = st.query_map([], |r| {
            Ok(OpenTurn {
                id: r.get(0)?,
                thread_id: r.get(1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Close turns left running by a previous daemon process with `turn_failed` (class
    /// `interrupted`) and mark every thread idle. Returns the number of turns closed.
    pub fn recover(&self) -> Result<usize> {
        let open = self.running_turns()?;
        for t in &open {
            self.append(
                &t.thread_id,
                &EventKind::TurnFailed {
                    turn_id: t.id.clone(),
                    class: "interrupted".into(),
                    message: "the daemon stopped while this turn was running".into(),
                },
            )?;
            self.finish_turn(&t.id, "failed")?;
        }
        self.w().execute(
            "UPDATE threads SET status = 'idle' WHERE status != 'idle'",
            [],
        )?;
        Ok(open.len())
    }

    /// Add a memory candidate (spec: memory-review). `created_at` is set here.
    pub fn insert_candidate(&self, c: &MemoryCandidate) -> Result<MemoryCandidate> {
        let mut c = c.clone();
        c.created_at = self.now();
        let (thread, seq, client) = match &c.source {
            FactSource::Thread { thread_id, seq } => (thread_id.clone(), *seq as i64, None),
            FactSource::Manual => (String::new(), 0, None),
            FactSource::Mcp { client } => (String::new(), 0, Some(client.clone())),
        };
        let entities =
            serde_json::to_string(&c.entities).map_err(|e| StoreError::Db(e.to_string()))?;
        self.w().execute(
            "INSERT INTO memory_candidates (id, text, kind, entities, private, thread_id, seq, replaces, created_at, mcp_client) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![c.id, c.text, c.kind, entities, c.private, thread, seq, c.replaces, c.created_at, client],
        )?;
        Ok(c)
    }

    /// Pending candidates, oldest first.
    pub fn list_candidates(&self) -> Result<Vec<MemoryCandidate>> {
        let c = self.r();
        let mut st = c.prepare(&format!(
            "SELECT {CANDIDATE_COLS} FROM memory_candidates ORDER BY created_at, id"
        ))?;
        let rows = st.query_map([], row_candidate)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn get_candidate(&self, id: &str) -> Result<Option<MemoryCandidate>> {
        Ok(self
            .r()
            .query_row(
                &format!("SELECT {CANDIDATE_COLS} FROM memory_candidates WHERE id = ?1"),
                [id],
                row_candidate,
            )
            .optional()?)
    }

    /// Remove a candidate; whether it existed.
    pub fn delete_candidate(&self, id: &str) -> Result<bool> {
        Ok(self
            .w()
            .execute("DELETE FROM memory_candidates WHERE id = ?1", [id])?
            > 0)
    }

    /// Remove candidates created before `before` (RFC 3339, stored format); how many.
    pub fn expire_candidates(&self, before: &str) -> Result<usize> {
        Ok(self.w().execute(
            "DELETE FROM memory_candidates WHERE created_at < ?1",
            [before],
        )?)
    }

    /// Record one MCP tool call (`time` is set here) and delete entries older than
    /// [`MCP_LOG_DAYS`].
    pub fn insert_mcp_access(&self, e: &McpAccess) -> Result<McpAccess> {
        let mut e = e.clone();
        e.time = self.now();
        let cutoff = format_ts((self.clock)() - MCP_LOG_DAYS * 86_400 * 1_000_000);
        let w = self.w();
        w.execute("DELETE FROM mcp_access WHERE time < ?1", [&cutoff])?;
        w.execute(
            "INSERT INTO mcp_access (time, client, tool, query, results) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![e.time, e.client, e.tool, e.query, e.results as i64],
        )?;
        Ok(e)
    }

    /// The newest `limit` MCP access entries within [`MCP_LOG_DAYS`], newest first.
    pub fn list_mcp_access(&self, limit: usize) -> Result<Vec<McpAccess>> {
        let cutoff = format_ts((self.clock)() - MCP_LOG_DAYS * 86_400 * 1_000_000);
        let c = self.r();
        let mut st = c.prepare(
            "SELECT time, client, tool, query, results FROM mcp_access WHERE time >= ?1 \
             ORDER BY time DESC, id DESC LIMIT ?2",
        )?;
        let rows = st.query_map(params![cutoff, limit as i64], |r| {
            Ok(McpAccess {
                time: r.get(0)?,
                client: r.get(1)?,
                tool: r.get(2)?,
                query: r.get(3)?,
                results: r.get::<_, i64>(4)? as u64,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Raw SQL on the writer (tests only: proves the journal rejects changes).
    #[doc(hidden)]
    pub fn execute_raw(&self, sql: &str) -> Result<usize> {
        Ok(self.w().execute(sql, [])?)
    }
}

/// Async handle: every call runs on the blocking pool.
#[derive(Clone)]
pub struct Store {
    db: Arc<Db>,
}

impl Store {
    pub fn open(path: &Path, clock: Clock) -> Result<Store> {
        Ok(Store {
            db: Arc::new(Db::open(path, clock)?),
        })
    }

    pub fn db(&self) -> &Db {
        &self.db
    }

    /// Run `f` with the database on the blocking pool.
    pub async fn call<T, F>(&self, f: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&Db) -> Result<T> + Send + 'static,
    {
        let db = self.db.clone();
        tokio::task::spawn_blocking(move || f(&db))
            .await
            .map_err(|e| StoreError::Db(format!("blocking task failed: {e}")))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// spec: thread-organization, "Purge after the keep period"
    #[test]
    fn purge_after_the_keep_period() {
        let t = tempfile::tempdir().unwrap();
        let start = 1_780_000_000_000_000i64;
        let now = Arc::new(std::sync::atomic::AtomicI64::new(start));
        let n = now.clone();
        let d = Db::open(
            &t.path().join(DB_FILE),
            Arc::new(move || n.load(std::sync::atomic::Ordering::SeqCst)),
        )
        .unwrap();
        let gone = d.create_thread(None).unwrap();
        let kept = d.create_thread(None).unwrap();
        d.append(&gone.id, &user("удалить меня")).unwrap();
        d.insert_turn("turn-1", &gone.id, "fake/m", 1).unwrap();
        d.append(&kept.id, &user("оставить")).unwrap();
        // the journal of a live thread stays append-only
        let err = d
            .w()
            .execute("DELETE FROM events WHERE thread_id = ?1", [&kept.id])
            .unwrap_err();
        assert!(err.to_string().contains("append-only"), "{err}");
        d.delete_thread(&gone.id).unwrap();
        let day = 86_400_000_000i64;
        assert!(d.purge_deleted(30 * day).unwrap().is_empty());
        now.store(start + 31 * day, std::sync::atomic::Ordering::SeqCst);
        assert_eq!(d.purge_deleted(30 * day).unwrap(), vec![gone.id.clone()]);
        assert!(matches!(
            d.get_thread(&gone.id),
            Err(StoreError::NotFound(_))
        ));
        assert_eq!(d.events_after(&kept.id, 0).unwrap().len(), 1);
    }

    /// spec: thread-organization, "Telegram day threads"
    #[test]
    fn telegram_day_threads_are_marked() {
        let t = tempfile::tempdir().unwrap();
        let path = t.path().join(DB_FILE);
        // a database from before the change: a day thread made by the bot then
        {
            let mut c = open_conn(&path).unwrap();
            for sql in &MIGRATIONS[..15] {
                c.execute_batch(sql).unwrap();
            }
            c.pragma_update(None, "user_version", 15).unwrap();
            let tx = c.transaction().unwrap();
            for (id, title) in [("old", "Чат в Телеграме, 2026-12-01"), ("mine", "План")]
            {
                tx.execute(
                    "INSERT INTO threads (id, title, status, created_at, updated_at) \
                     VALUES (?1, ?2, 'idle', 'x', 'x')",
                    params![id, title],
                )
                .unwrap();
            }
            tx.commit().unwrap();
        }
        let d = Db::open(&path, system_clock()).unwrap();
        assert_eq!(
            d.get_thread("old").unwrap().source.as_deref(),
            Some("telegram")
        );
        assert_eq!(d.get_thread("mine").unwrap().source, None);
        let new = d.create_thread(Some("Telegram, 2026-12-03")).unwrap();
        d.set_telegram_chat_thread("2026-12-03", &new.id).unwrap();
        assert_eq!(
            d.get_thread(&new.id).unwrap().source.as_deref(),
            Some("telegram")
        );
    }

    /// spec: thread-organization, "Search in titles and messages"
    #[test]
    fn search_folds_case_and_yo() {
        let t = tempfile::tempdir().unwrap();
        let d = Db::open(&t.path().join(DB_FILE), system_clock()).unwrap();
        let a = d.create_thread(Some("Смета")).unwrap();
        d.append(&a.id, &user("Сравни ЁЛКИ и сосны для кухни"))
            .unwrap();
        let b = d.create_thread(Some("Подарок маме")).unwrap();
        let q = |s: &str| ThreadQuery {
            q: Some(s.into()),
            ..ThreadQuery::default()
        };
        let hits = d.query_threads(&q("елки кухни")).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, a.id);
        assert_eq!(
            hits[0].snippet.as_deref(),
            Some("Сравни ЁЛКИ и сосны для кухни")
        );
        let hits = d.query_threads(&q("подарок")).unwrap();
        assert_eq!(
            (hits.len(), hits[0].id.as_str(), hits[0].snippet.as_deref()),
            (1, b.id.as_str(), None)
        );
        assert!(d.query_threads(&q("елки подарок")).unwrap().is_empty());
    }

    #[test]
    fn snippet_cuts_around_the_match() {
        let long = format!("{} смета {}", "слово ".repeat(40), "конец ".repeat(40));
        let s = snippet(&long, &["смета".to_string()]);
        assert!(s.starts_with('…') && s.ends_with('…'), "{s}");
        assert!(s.contains("смета"), "{s}");
        assert!(s.chars().count() <= SNIPPET_CHARS + 2, "{s}");
    }

    #[test]
    fn candidates_expire() {
        let t = tempfile::tempdir().unwrap();
        let start = 1_780_000_000_000_000i64; // µs
        let now = Arc::new(std::sync::atomic::AtomicI64::new(start));
        let n = now.clone();
        let d = Db::open(
            &t.path().join(DB_FILE),
            Arc::new(move || n.load(std::sync::atomic::Ordering::SeqCst)),
        )
        .unwrap();
        let c = |id: &str| MemoryCandidate {
            id: id.into(),
            text: "Живёт в Казани".into(),
            kind: "fact".into(),
            entities: vec!["казань".into()],
            private: false,
            source: FactSource::Thread {
                thread_id: "th".into(),
                seq: 1,
            },
            replaces: None,
            replaces_text: None,
            created_at: String::new(),
        };
        d.insert_candidate(&c("old")).unwrap();
        let day = 86_400_000_000i64;
        now.store(start + 31 * day, std::sync::atomic::Ordering::SeqCst);
        d.insert_candidate(&c("new")).unwrap();
        let cutoff = format_ts(start + day); // 30 days before "now"
        assert_eq!(d.expire_candidates(&cutoff).unwrap(), 1);
        let left = d.list_candidates().unwrap();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].id, "new");
        assert_eq!(left[0].entities, ["казань"]);
        assert!(d.delete_candidate("new").unwrap());
        assert!(!d.delete_candidate("new").unwrap());
    }

    #[test]
    fn mcp_candidate_keeps_its_client() {
        let (_t, d) = db();
        let c = MemoryCandidate {
            id: "c1".into(),
            text: "Предпочитает TypeScript".into(),
            kind: "preference".into(),
            entities: vec![],
            private: false,
            source: FactSource::Mcp {
                client: "claude-code".into(),
            },
            replaces: None,
            replaces_text: None,
            created_at: String::new(),
        };
        d.insert_candidate(&c).unwrap();
        let got = d.get_candidate("c1").unwrap().unwrap();
        assert_eq!(got.source, c.source);
    }

    #[test]
    fn mcp_log_keeps_90_days() {
        let t = tempfile::tempdir().unwrap();
        let start = 1_780_000_000_000_000i64;
        let now = Arc::new(std::sync::atomic::AtomicI64::new(start));
        let n = now.clone();
        let d = Db::open(
            &t.path().join(DB_FILE),
            Arc::new(move || n.load(std::sync::atomic::Ordering::SeqCst)),
        )
        .unwrap();
        let e = |q: &str| McpAccess {
            time: String::new(),
            client: "codex".into(),
            tool: "memory_search".into(),
            query: q.into(),
            results: 2,
        };
        d.insert_mcp_access(&e("old")).unwrap();
        let day = 86_400_000_000i64;
        now.store(start + 89 * day, std::sync::atomic::Ordering::SeqCst);
        d.insert_mcp_access(&e("mid")).unwrap();
        assert_eq!(d.list_mcp_access(10).unwrap().len(), 2);
        now.store(start + 91 * day, std::sync::atomic::Ordering::SeqCst);
        // listing hides it at once; the next insert deletes it
        let l = d.list_mcp_access(10).unwrap();
        assert_eq!(
            l.iter().map(|e| e.query.as_str()).collect::<Vec<_>>(),
            ["mid"]
        );
        d.insert_mcp_access(&e("new")).unwrap();
        let n: i64 = d
            .r()
            .query_row("SELECT count(*) FROM mcp_access", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 2);
        let l = d.list_mcp_access(1).unwrap();
        assert_eq!(l[0].query, "new");
        assert_eq!(l[0].results, 2);
    }

    fn db() -> (tempfile::TempDir, Db) {
        let t = tempfile::tempdir().unwrap();
        let d = Db::open(&t.path().join(DB_FILE), system_clock()).unwrap();
        (t, d)
    }

    fn user(text: &str) -> EventKind {
        EventKind::user(text)
    }

    #[test]
    fn migrations_are_idempotent() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join(DB_FILE);
        let a = Db::open(&p, system_clock()).unwrap();
        let th = a.create_thread(Some("x")).unwrap();
        drop(a);
        let b = Db::open(&p, system_clock()).unwrap();
        assert_eq!(b.get_thread(&th.id).unwrap().title.as_deref(), Some("x"));
        let v: i64 = b
            .r()
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(v, MIGRATIONS.len() as i64);
        let mode: String = b
            .r()
            .pragma_query_value(None, "journal_mode", |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    fn list_order_by_last_update() {
        let (_t, d) = db();
        let a = d.create_thread(None).unwrap();
        let b = d.create_thread(None).unwrap();
        assert_eq!(d.list_threads().unwrap()[0].id, b.id);
        d.append(&a.id, &user("hi")).unwrap();
        let ids: Vec<_> = d
            .list_threads()
            .unwrap()
            .into_iter()
            .map(|t| t.id)
            .collect();
        assert_eq!(ids, [a.id, b.id]);
    }

    #[test]
    fn unknown_thread_is_not_found() {
        let (_t, d) = db();
        assert!(matches!(d.get_thread("nope"), Err(StoreError::NotFound(_))));
        assert!(matches!(
            d.append("nope", &user("x")),
            Err(StoreError::NotFound(_))
        ));
        assert!(matches!(
            d.events_after("nope", 0),
            Err(StoreError::NotFound(_))
        ));
    }

    #[test]
    fn seq_monotonic_per_thread() {
        let (_t, d) = db();
        let a = d.create_thread(None).unwrap();
        let b = d.create_thread(None).unwrap();
        let s: Vec<u64> = (0..3)
            .map(|i| d.append(&a.id, &user(&i.to_string())).unwrap().seq)
            .collect();
        assert_eq!(s, [1, 2, 3]);
        assert_eq!(d.append(&b.id, &user("b")).unwrap().seq, 1);
        let after: Vec<u64> = d
            .events_after(&a.id, 1)
            .unwrap()
            .iter()
            .map(|e| e.seq)
            .collect();
        assert_eq!(after, [2, 3]);
    }

    #[test]
    fn events_immutable() {
        let (_t, d) = db();
        let a = d.create_thread(None).unwrap();
        d.append(&a.id, &user("keep")).unwrap();
        assert!(d.execute_raw("UPDATE events SET payload = '{}'").is_err());
        assert!(d.execute_raw("DELETE FROM events").is_err());
        assert_eq!(d.events_after(&a.id, 0).unwrap().len(), 1);
    }

    #[test]
    fn title_defaults_to_first_message() {
        let (_t, d) = db();
        let a = d.create_thread(None).unwrap();
        let long = "я".repeat(100);
        d.append(&a.id, &user(&long)).unwrap();
        d.append(&a.id, &user("second")).unwrap();
        let title = d.get_thread(&a.id).unwrap().title.unwrap();
        assert_eq!(title.chars().count(), TITLE_CHARS);
        let named = d.create_thread(Some("Named")).unwrap();
        d.append(&named.id, &user("x")).unwrap();
        assert_eq!(
            d.get_thread(&named.id).unwrap().title.as_deref(),
            Some("Named")
        );
    }

    #[test]
    fn timestamps_sort_and_are_rfc3339() {
        let fixed: Clock = Arc::new(|| 1_764_547_200_000_000);
        let t = tempfile::tempdir().unwrap();
        let d = Db::open(&t.path().join(DB_FILE), fixed).unwrap();
        let a = d.create_thread(None).unwrap();
        let b = d.create_thread(None).unwrap();
        assert_eq!(a.created_at, "2025-12-01T00:00:00.000000Z");
        assert!(b.created_at > a.created_at, "strictly increasing");
        assert!(a.created_at.parse::<jiff::Timestamp>().is_ok());
    }

    #[test]
    fn recover_closes_running_turns() {
        let (_t, d) = db();
        let a = d.create_thread(None).unwrap();
        d.append(&a.id, &user("q")).unwrap();
        d.insert_turn("t1", &a.id, "m/x", 1).unwrap();
        d.set_status(&a.id, ThreadStatus::Running).unwrap();
        assert_eq!(d.recover().unwrap(), 1);
        assert_eq!(d.get_thread(&a.id).unwrap().status, ThreadStatus::Idle);
        let last = d.events_after(&a.id, 0).unwrap().pop().unwrap();
        assert!(
            matches!(last.kind, EventKind::TurnFailed { ref class, .. } if class == "interrupted")
        );
        assert_eq!(d.recover().unwrap(), 0);
    }
}
