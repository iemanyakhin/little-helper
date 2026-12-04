//! Undoable actions (change undoable-actions; ux-research-2026-12 §6.2).
//!
//! Tools that change only the user's own local data (groups A and B: Inbox, tasks, reminders,
//! goal check-ins, meetings with people, memory on an explicit «запомни»/«забудь») run without
//! an approval card. Each such call — and an approved office edit — leaves a [`Done`] in its
//! [`DoneSink`]: a one-line summary and the inverse operation ([`UndoOp`]). The runner journals
//! `action_done` and stores the operation in `undo_log` for [`UNDO_WINDOW_MINUTES`];
//! `POST /v1/undo/{id}` runs it ([`Reverter::revert`]) and journals `action_undone`.

use std::sync::{Arc, Mutex};

use lh_proto::goals::KeyResult;
use lh_proto::tasks::TaskItem;
use serde::{Deserialize, Serialize};

/// How long an action can be undone. The app shows the toast for 10 s; the line in the chat
/// keeps «Отменить» for this long. Later changes are made by hand (they may have been built on).
pub const UNDO_WINDOW_MINUTES: i64 = 60;

/// Expired entries are kept this long for the history, then dropped.
pub const UNDO_KEEP_DAYS: i64 = 7;

/// The inverse of one action, stored as JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum UndoOp {
    /// `inbox_add`: the item goes away while it is still unprocessed in the Inbox.
    InboxDelete { id: String },
    /// `task_add`: the item goes away unless it changed since.
    TaskDelete { id: String, updated_at: String },
    /// `task_update`: the item gets back its previous state unless it changed again.
    TaskRestore {
        before: Box<TaskItem>,
        updated_at: String,
    },
    /// `reminder_add`: the reminder is cancelled if it has not gone out.
    ReminderCancel { id: String },
    /// `goal_checkin`: the check-in is removed and its key result restored.
    CheckinRevert {
        checkin_id: String,
        before: Box<KeyResult>,
    },
    /// `interaction_add`: the meeting or conversation record goes away.
    InteractionDelete { id: String },
    /// `memory_remember`: the new fact is erased (it never was).
    FactErase { id: String },
    /// `memory_remember` without an explicit request: the suggestion goes away.
    CandidateReject { id: String },
    /// `memory_forget`: the fact is current again (as a new version with the same text).
    FactRestore { fact: Box<lh_memory::Fact> },
    /// `office_edit`: the document gets back its previous version.
    OfficeUndo { version: String },
    /// A milestone moved or edited on the plan gets its previous state back (change add-gantt).
    MilestoneRestore {
        before: Box<lh_proto::plan::Milestone>,
        updated_at: String,
    },
    /// A deleted milestone comes back.
    MilestoneRecreate {
        milestone: Box<lh_proto::plan::Milestone>,
    },
    /// A key result's own target date set on the plan goes back.
    KeyResultDateRestore {
        goal_id: String,
        kr_id: String,
        before: Option<String>,
        updated_at: String,
    },
}

/// What one call did, for the user: a localized line and, when it can be undone, the inverse.
#[derive(Debug, Clone, PartialEq)]
pub struct Done {
    pub summary: String,
    pub op: Option<UndoOp>,
}

/// Where a tool call reports what it did (shared with the runner through `ToolCtx`).
#[derive(Debug, Clone, Default)]
pub struct DoneSink(Arc<Mutex<Vec<Done>>>);

impl DoneSink {
    pub fn push(&self, summary: impl Into<String>, op: Option<UndoOp>) {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).push(Done {
            summary: summary.into(),
            op,
        });
    }

    pub fn take(&self) -> Vec<Done> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(|p| p.into_inner()))
    }
}

/// Why an inverse operation could not run.
#[derive(Debug, PartialEq)]
pub enum RevertError {
    /// The data changed after the action (or is gone): the user fixes it by hand.
    Conflict(String),
    Internal(String),
}

impl std::fmt::Display for RevertError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RevertError::Conflict(m) | RevertError::Internal(m) => f.write_str(m),
        }
    }
}

fn conflict(e: impl std::fmt::Display) -> RevertError {
    RevertError::Conflict(e.to_string())
}

/// The services inverse operations need; each is optional so tests wire only what they use.
#[derive(Default, Clone)]
pub struct Reverter {
    pub inbox: Option<Arc<crate::inbox::Inbox>>,
    pub tasks: Option<Arc<crate::tasks::Tasks>>,
    pub reminders: Option<Arc<crate::reminders::Reminders>>,
    pub goals: Option<Arc<crate::goals::Goals>>,
    pub people: Option<Arc<crate::people::People>>,
    pub memory: Option<Arc<crate::memory::Memory>>,
    /// `<data>/office/versions`.
    pub office_versions: Option<std::path::PathBuf>,
    pub plans: Option<Arc<crate::plans::Plans>>,
}

fn missing(what: &str) -> RevertError {
    RevertError::Internal(format!("{what} is not available in this daemon"))
}

impl Reverter {
    /// Run one inverse operation.
    pub async fn revert(&self, op: &UndoOp) -> Result<(), RevertError> {
        match op {
            UndoOp::InboxDelete { id } => {
                let inbox = self.inbox.as_ref().ok_or_else(|| missing("inbox"))?;
                let it = inbox.get(id).await.map_err(conflict)?;
                if it.status != "inbox" {
                    return Err(RevertError::Conflict(format!(
                        "inbox item {id} was already processed"
                    )));
                }
                inbox.delete(id).await.map_err(conflict)
            }
            UndoOp::TaskDelete { id, updated_at } => self
                .tasks
                .as_ref()
                .ok_or_else(|| missing("tasks"))?
                .delete_unchanged(id, updated_at)
                .await
                .map_err(conflict),
            UndoOp::TaskRestore { before, updated_at } => self
                .tasks
                .as_ref()
                .ok_or_else(|| missing("tasks"))?
                .restore((**before).clone(), updated_at)
                .await
                .map(|_| ())
                .map_err(conflict),
            UndoOp::ReminderCancel { id } => self
                .reminders
                .as_ref()
                .ok_or_else(|| missing("reminders"))?
                .cancel(id)
                .await
                .map(|_| ())
                .map_err(conflict),
            UndoOp::CheckinRevert { checkin_id, before } => self
                .goals
                .as_ref()
                .ok_or_else(|| missing("goals"))?
                .revert_checkin(checkin_id, (**before).clone())
                .await
                .map(|_| ())
                .map_err(conflict),
            UndoOp::InteractionDelete { id } => self
                .people
                .as_ref()
                .ok_or_else(|| missing("people"))?
                .delete_interaction(id)
                .await
                .map_err(conflict),
            UndoOp::FactErase { id } => {
                let m = self.memory.as_ref().ok_or_else(|| missing("memory"))?;
                let f = m.get(id).await.map_err(conflict)?;
                if !f.is_current() || f.superseded_by.is_some() {
                    return Err(RevertError::Conflict(format!(
                        "fact {id} changed after it was remembered"
                    )));
                }
                m.erase(id).await.map_err(conflict)
            }
            UndoOp::CandidateReject { id } => self
                .memory
                .as_ref()
                .ok_or_else(|| missing("memory"))?
                .reject(id)
                .await
                .map_err(conflict),
            UndoOp::FactRestore { fact } => {
                let m = self.memory.as_ref().ok_or_else(|| missing("memory"))?;
                let now = m.get(&fact.id).await.map_err(conflict)?;
                if now.is_current() || now.superseded_by.is_some() {
                    return Err(RevertError::Conflict(format!(
                        "fact {} changed after it was forgotten",
                        fact.id
                    )));
                }
                m.add(lh_memory::NewFact {
                    text: fact.text.clone(),
                    kind: fact.kind,
                    entities: fact.entities.clone(),
                    source: fact.source.clone(),
                    confidence: fact.confidence,
                    private: fact.private,
                    pinned: fact.pinned,
                    scope: fact.scope.clone(),
                })
                .await
                .map(|_| ())
                .map_err(conflict)
            }
            UndoOp::OfficeUndo { version } => {
                let dir = self
                    .office_versions
                    .clone()
                    .ok_or_else(|| missing("office versions"))?;
                let v = version.clone();
                tokio::task::spawn_blocking(move || {
                    lh_office::edit::Versions::new(dir).undo(&v, false)
                })
                .await
                .map_err(|e| RevertError::Internal(e.to_string()))?
                .map(|_| ())
                .map_err(conflict)
            }
            UndoOp::MilestoneRestore { before, updated_at } => self
                .plans
                .as_ref()
                .ok_or_else(|| missing("plans"))?
                .restore_milestone((**before).clone(), updated_at)
                .await
                .map_err(conflict),
            UndoOp::MilestoneRecreate { milestone } => self
                .plans
                .as_ref()
                .ok_or_else(|| missing("plans"))?
                .recreate_milestone((**milestone).clone())
                .await
                .map_err(conflict),
            UndoOp::KeyResultDateRestore {
                goal_id,
                kr_id,
                before,
                updated_at,
            } => self
                .plans
                .as_ref()
                .ok_or_else(|| missing("plans"))?
                .restore_kr_date(goal_id, kr_id, before.clone(), updated_at)
                .await
                .map_err(conflict),
        }
    }
}

/// Whether the user's message asks explicitly to remember (`forget: false`) or to forget
/// something (ux-research §6.2 group B): then memory tools run without a card.
pub fn explicit_memory_request(text: &str, forget: bool) -> bool {
    let t = lh_memory::fold(text);
    let words: &[&str] = if forget {
        &[
            "забуд",
            "забыть",
            "забыва",
            "не помни",
            "больше не учитыва",
            "forget",
        ]
    } else {
        &[
            "запомн",
            "запомина",
            "помни",
            "не забудь",
            "remember",
            "keep in mind",
        ]
    };
    words.iter().any(|w| t.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_requests() {
        assert!(explicit_memory_request("Запомни: я не пью кофе", false));
        assert!(explicit_memory_request(
            "please remember that I hate mornings",
            false
        ));
        assert!(!explicit_memory_request("я не пью кофе", false));
        assert!(explicit_memory_request("Забудь, что я живу в Москве", true));
        assert!(!explicit_memory_request("Запомни: я живу в Казани", true));
    }

    #[test]
    fn ops_round_trip_as_json() {
        let op = UndoOp::TaskDelete {
            id: "t1".into(),
            updated_at: "2026-12-03T10:00:00.000000Z".into(),
        };
        let s = serde_json::to_string(&op).unwrap();
        assert!(s.contains("\"op\":\"task_delete\""), "{s}");
        assert_eq!(serde_json::from_str::<UndoOp>(&s).unwrap(), op);
    }

    #[test]
    fn sink_collects_in_order() {
        let s = DoneSink::default();
        s.clone().push("a", None);
        s.push("b", Some(UndoOp::InboxDelete { id: "i".into() }));
        let got = s.take();
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].summary, "a");
        assert!(s.take().is_empty());
    }
}
