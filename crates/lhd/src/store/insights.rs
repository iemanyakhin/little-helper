//! Journal reads for usage, activity and permissions (spec: daemon-insights). The journal
//! stays the source of truth: these are queries over `events` (and `threads` for titles).

use lh_proto::{EventKind, ThreadEvent, TokenUsage};
use rusqlite::params;

use super::{Db, Result, row_event};

/// A finished turn: when it finished, its model (from its `turn_started`) and token usage.
#[derive(Debug, Clone, PartialEq)]
pub struct FinishedTurn {
    pub ts: String,
    pub model: String,
    pub usage: TokenUsage,
}

/// Journal events of one thread, with its title.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreadSlice {
    pub thread_id: String,
    pub title: Option<String>,
    pub events: Vec<ThreadEvent>,
}

/// Event types an activity summary reads.
const ACTIVITY_TYPES: &str = "'turn_started', 'turn_finished', 'turn_failed', 'turn_stopped', \
                              'tool_call', 'approval_requested'";

impl Db {
    /// Turns finished at or after `since` (RFC 3339 UTC, as stored).
    pub fn finished_turns(&self, since: &str) -> Result<Vec<FinishedTurn>> {
        let c = self.r();
        let mut st = c.prepare(
            "SELECT e.ts, e.payload, \
               (SELECT json_extract(s.payload, '$.model') FROM events s \
                 WHERE s.thread_id = e.thread_id AND s.type = 'turn_started' \
                   AND json_extract(s.payload, '$.turn_id') = json_extract(e.payload, '$.turn_id') \
                 LIMIT 1) \
             FROM events e WHERE e.type = 'turn_finished' AND e.ts >= ?1 ORDER BY e.ts",
        )?;
        let rows = st.query_map(params![since], |r| {
            let payload: String = r.get(1)?;
            let model: Option<String> = r.get(2)?;
            Ok((r.get::<_, String>(0)?, payload, model))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (ts, payload, model) = row?;
            let usage = match serde_json::from_str::<EventKind>(&payload) {
                Ok(EventKind::TurnFinished { usage, .. }) => usage,
                _ => TokenUsage::default(),
            };
            out.push(FinishedTurn {
                ts,
                model: model.unwrap_or_else(|| "unknown".to_string()),
                usage,
            });
        }
        Ok(out)
    }

    /// The newest `limit` turns: for each thread that has one, its title and the events of
    /// those turns (start, end, tool calls, approval requests), in journal order.
    pub fn recent_turn_events(&self, limit: usize) -> Result<Vec<ThreadSlice>> {
        let c = self.r();
        let mut st = c.prepare(
            "SELECT e.thread_id, e.seq FROM events e WHERE e.type = 'turn_started' \
             ORDER BY e.ts DESC LIMIT ?1",
        )?;
        let starts = st
            .query_map(params![limit as i64], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        // per thread: from its oldest selected start on
        let mut first: Vec<(String, i64)> = Vec::new();
        for (t, seq) in starts {
            match first.iter_mut().find(|f| f.0 == t) {
                Some(f) => f.1 = f.1.min(seq),
                None => first.push((t, seq)),
            }
        }
        let mut out = Vec::new();
        for (thread_id, from) in first {
            let title: Option<String> = c.query_row(
                "SELECT title FROM threads WHERE id = ?1",
                [&thread_id],
                |r| r.get(0),
            )?;
            let mut st = c.prepare(&format!(
                "SELECT seq, ts, payload FROM events WHERE thread_id = ?1 AND seq >= ?2 \
                 AND type IN ({ACTIVITY_TYPES}) ORDER BY seq"
            ))?;
            let events = st
                .query_map(params![thread_id, from], row_event)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            out.push(ThreadSlice {
                thread_id,
                title,
                events,
            });
        }
        Ok(out)
    }

    /// `approval_resolved` and `grant_revoked` events of every thread that has any.
    pub fn grant_events(&self) -> Result<Vec<ThreadSlice>> {
        let c = self.r();
        let mut st = c.prepare(
            "SELECT e.thread_id, t.title, e.seq, e.ts, e.payload FROM events e \
             JOIN threads t ON t.id = e.thread_id \
             WHERE e.type IN ('approval_resolved', 'grant_revoked') ORDER BY e.thread_id, e.seq",
        )?;
        let rows = st.query_map([], |r| {
            let thread_id: String = r.get(0)?;
            let title: Option<String> = r.get(1)?;
            let payload: String = r.get(4)?;
            let kind: EventKind = serde_json::from_str(&payload).map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    4,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })?;
            Ok((
                thread_id,
                title,
                ThreadEvent {
                    seq: r.get::<_, i64>(2)? as u64,
                    ts: r.get(3)?,
                    kind,
                },
            ))
        })?;
        let mut out: Vec<ThreadSlice> = Vec::new();
        for row in rows {
            let (thread_id, title, ev) = row?;
            match out.last_mut() {
                Some(s) if s.thread_id == thread_id => s.events.push(ev),
                _ => out.push(ThreadSlice {
                    thread_id,
                    title,
                    events: vec![ev],
                }),
            }
        }
        Ok(out)
    }
}
