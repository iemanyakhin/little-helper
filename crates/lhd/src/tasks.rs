//! Task items and projects (spec: tasks-lists; add-tasks-lists design): create, edit,
//! complete, defer, move between lists, projects, list views, the "what now" ranking and
//! `tasks_changed` events. Dates are computed by code against the daemon clock.

use std::sync::Arc;

use jiff::ZonedDateTime;
use lh_proto::{
    CREATE_LISTS, Completed, DeferRequest, MOVE_LISTS, MoveRequest, NewProject, NewTask, NextList,
    NowAnswer, NowFilters, PROJECT_STATUSES, Project, ProjectCompleteRequest, ProjectDetail,
    ProjectPatch, ProjectRows, SomedayList, SuggestedDate, TASK_STATUSES, TaskItem, TaskPatch,
    TasksChanged, WaitingList,
};
use tokio::sync::{Mutex, broadcast};

use crate::clarify::{ClarifyError, edit_due, normalize_context};
use crate::inbox::Inbox;
use crate::lists;
use crate::store::{Store, StoreError};
use crate::temporal::TimeCtx;

pub const MAX_TITLE_CHARS: usize = 300;
pub const MAX_NOTES_CHARS: usize = 20_000;
pub const MAX_PERSON_CHARS: usize = 120;

/// A plan date: `YYYY-MM-DD` only (dates of the plan come from a drag or a date field, never
/// from a phrase); empty clears.
pub fn plan_day(s: &str, field: &str) -> Result<Option<String>> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    match s.parse::<jiff::civil::Date>() {
        Ok(d) if s.len() == 10 => Ok(Some(d.to_string())),
        _ => Err(TasksError::Invalid(format!(
            "{field} `{s}` is not a date YYYY-MM-DD"
        ))),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum TasksError {
    Invalid(String),
    NotFound(String),
    Conflict(String),
    ModuleDisabled,
    Internal(String),
}

impl TasksError {
    pub fn code(&self) -> &'static str {
        match self {
            TasksError::Invalid(_) => "invalid_request",
            TasksError::NotFound(_) => "not_found",
            TasksError::Conflict(_) => "conflict",
            TasksError::ModuleDisabled => "module_disabled",
            TasksError::Internal(_) => "internal",
        }
    }
}

impl std::fmt::Display for TasksError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TasksError::Invalid(m)
            | TasksError::NotFound(m)
            | TasksError::Conflict(m)
            | TasksError::Internal(m) => write!(f, "{m}"),
            TasksError::ModuleDisabled => write!(
                f,
                "the productivity module is off; turn it on to change tasks (lh module enable productivity)"
            ),
        }
    }
}

impl From<StoreError> for TasksError {
    fn from(e: StoreError) -> Self {
        TasksError::Internal(e.to_string())
    }
}

pub type Result<T, E = TasksError> = std::result::Result<T, E>;

/// The `tasks_changed` channel, shared with clarify (accept creates items).
#[derive(Clone)]
pub struct TaskEvents(broadcast::Sender<TasksChanged>);

impl Default for TaskEvents {
    fn default() -> Self {
        TaskEvents(broadcast::channel(64).0)
    }
}

impl TaskEvents {
    pub fn subscribe(&self) -> broadcast::Receiver<TasksChanged> {
        self.0.subscribe()
    }

    pub fn item(&self, change: &str, it: &TaskItem) {
        let _ = self.0.send(TasksChanged {
            change: change.into(),
            kind: "item".into(),
            id: it.id.clone(),
            item: Some(it.clone()),
            project: None,
        });
    }

    pub fn project(&self, change: &str, p: &Project) {
        let _ = self.0.send(TasksChanged {
            change: change.into(),
            kind: "project".into(),
            id: p.id.clone(),
            item: None,
            project: Some(p.clone()),
        });
    }

    fn deleted(&self, kind: &str, id: &str) {
        let _ = self.0.send(TasksChanged {
            change: "deleted".into(),
            kind: kind.into(),
            id: id.into(),
            item: None,
            project: None,
        });
    }
}

fn not_found(kind: &str, id: &str) -> TasksError {
    TasksError::NotFound(format!("{kind} {id} not found"))
}

fn same_outcome(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

fn text(v: &str, what: &str, max: usize) -> Result<String> {
    let t = v.trim();
    if t.is_empty() {
        return Err(TasksError::Invalid(format!("`{what}` must not be empty")));
    }
    if t.chars().count() > max {
        return Err(TasksError::Invalid(format!(
            "`{what}` is longer than {max} characters"
        )));
    }
    Ok(t.to_string())
}

/// `None` for an empty value (clears), else the checked text.
fn optional(v: &str, what: &str, max: usize) -> Result<Option<String>> {
    if v.trim().is_empty() {
        Ok(None)
    } else {
        text(v, what, max).map(Some)
    }
}

fn contexts(v: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in v.iter().filter_map(|c| normalize_context(c)) {
        if !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

fn energy(v: &str) -> Result<Option<String>> {
    if v.trim().is_empty() {
        return Ok(None);
    }
    lists::energy_rank(v)
        .map(|i| Some(lh_proto::ENERGIES[i].to_string()))
        .ok_or_else(|| TasksError::Invalid(format!("energy `{v}`: expected low, medium or high")))
}

fn estimate(m: u32) -> Option<u32> {
    (m > 0).then_some(m.min(1440))
}

fn one_of(v: &str, known: &[&str], what: &str) -> Result<String> {
    let v = v.trim().to_lowercase();
    if known.contains(&v.as_str()) {
        Ok(v)
    } else {
        Err(TasksError::Invalid(format!(
            "unknown {what} `{v}`; expected one of: {}",
            known.join(", ")
        )))
    }
}

/// Query of `GET /v1/now` before validation.
#[derive(Debug, Clone, Default)]
pub struct NowQuery {
    pub contexts: Vec<String>,
    pub time: Option<String>,
    pub energy: Option<String>,
    pub limit: Option<usize>,
}

/// Task items and projects over `lh.db`.
pub struct Tasks {
    store: Store,
    time: Arc<TimeCtx>,
    inbox: Arc<Inbox>,
    events: TaskEvents,
    /// Serializes read-modify-write operations.
    write: Mutex<()>,
}

impl Tasks {
    pub fn new(store: Store, time: Arc<TimeCtx>, inbox: Arc<Inbox>, events: TaskEvents) -> Tasks {
        Tasks {
            store,
            time,
            inbox,
            events,
            write: Mutex::new(()),
        }
    }

    pub fn events(&self) -> &TaskEvents {
        &self.events
    }

    pub fn now(&self) -> ZonedDateTime {
        self.time.now()
    }

    pub fn module_enabled(&self) -> bool {
        self.inbox.module_enabled()
    }

    fn gate(&self) -> Result<()> {
        if self.module_enabled() {
            Ok(())
        } else {
            Err(TasksError::ModuleDisabled)
        }
    }

    fn stamp(&self) -> String {
        self.store.db().stamp()
    }

    /// An ISO date or datetime, or a phrase resolved against now; empty clears.
    pub async fn date(&self, input: &str) -> Result<Option<SuggestedDate>> {
        if input.trim().is_empty() {
            return Ok(None);
        }
        let prefs = self.time.prefs().await;
        edit_due(input, &self.now(), &prefs)
            .map(Some)
            .map_err(|e| match e {
                ClarifyError::Invalid(m) => TasksError::Invalid(m),
                other => TasksError::Internal(other.to_string()),
            })
    }

    /// The same, without memory rules (sync previews for tool approvals).
    pub fn preview_date(&self, input: &str) -> Result<Option<SuggestedDate>> {
        if input.trim().is_empty() {
            return Ok(None);
        }
        edit_due(input, &self.now(), &lh_time::Prefs::default())
            .map(Some)
            .map_err(|e| TasksError::Invalid(e.to_string()))
    }

    pub async fn get(&self, id: &str) -> Result<TaskItem> {
        let key = id.to_string();
        self.store
            .call(move |db| db.get_task(&key))
            .await?
            .ok_or_else(|| not_found("task item", id))
    }

    pub fn get_sync(&self, id: &str) -> Result<TaskItem> {
        self.store
            .db()
            .get_task(id)?
            .ok_or_else(|| not_found("task item", id))
    }

    /// Synchronous project read (approval descriptions are prepared synchronously).
    pub fn get_project_sync(&self, id: &str) -> Result<Project> {
        self.store
            .db()
            .get_project(id)?
            .ok_or_else(|| not_found("project", id))
    }

    pub async fn get_project(&self, id: &str) -> Result<Project> {
        let key = id.to_string();
        self.store
            .call(move |db| db.get_project(&key))
            .await?
            .ok_or_else(|| not_found("project", id))
    }

    async fn all_items(&self) -> Result<Vec<TaskItem>> {
        Ok(self.store.call(|db| db.list_tasks(None)).await?)
    }

    async fn all_projects(&self) -> Result<Vec<Project>> {
        Ok(self.store.call(|db| db.list_projects(None)).await?)
    }

    /// An open (active or someday) project by outcome, or a new active one (not stored yet).
    async fn project_by_outcome(&self, outcome: &str) -> Result<(Project, bool)> {
        let outcome = text(outcome, "project", MAX_TITLE_CHARS)?;
        let found = self.all_projects().await?.into_iter().find(|p| {
            (p.status == "active" || p.status == "someday") && same_outcome(&p.outcome, &outcome)
        });
        if let Some(p) = found {
            return Ok((p, false));
        }
        let now = self.stamp();
        Ok((
            Project {
                id: uuid::Uuid::now_v7().to_string(),
                outcome,
                status: "active".into(),
                created_at: now.clone(),
                updated_at: now,
                completed_at: None,
            },
            true,
        ))
    }

    /// The id of an active or someday project with this outcome.
    pub async fn project_id_by_outcome(&self, outcome: &str) -> Result<String> {
        self.all_projects()
            .await?
            .into_iter()
            .find(|p| {
                (p.status == "active" || p.status == "someday") && same_outcome(&p.outcome, outcome)
            })
            .map(|p| p.id)
            .ok_or_else(|| TasksError::Invalid(format!("no open project «{}»", outcome.trim())))
    }

    async fn save(&self, projects: Vec<Project>, items: Vec<TaskItem>) -> Result<()> {
        Ok(self
            .store
            .call(move |db| db.save_tasks(&projects, &items))
            .await?)
    }

    /// `POST /v1/tasks`.
    pub async fn create(&self, req: NewTask) -> Result<TaskItem> {
        self.gate()?;
        let _w = self.write.lock().await;
        let title = text(&req.title, "title", MAX_TITLE_CHARS)?;
        let list = one_of(req.list.as_deref().unwrap_or("next"), CREATE_LISTS, "list")?;
        let waiting_on = match &req.waiting_on {
            Some(w) => optional(w, "waiting_on", MAX_PERSON_CHARS)?,
            None => None,
        };
        if list == "waiting" && waiting_on.is_none() {
            return Err(TasksError::Invalid(
                "a waiting item needs `waiting_on` (the person)".into(),
            ));
        }
        let notes = match &req.notes {
            Some(n) => optional(n, "notes", MAX_NOTES_CHARS)?,
            None => None,
        };
        let energy = match &req.energy {
            Some(e) => energy(e)?,
            None => None,
        };
        let due = match &req.due {
            Some(d) => self.date(d).await?,
            None => None,
        };
        let defer_until = match &req.defer_until {
            Some(d) => self.date(d).await?,
            None => None,
        };
        let mut new_projects = Vec::new();
        let project_id = match (&req.project_id, &req.project) {
            (Some(id), _) if !id.trim().is_empty() => Some(self.existing_project(id).await?.id),
            (_, Some(o)) if !o.trim().is_empty() => {
                let (p, new) = self.project_by_outcome(o).await?;
                let id = p.id.clone();
                if new {
                    new_projects.push(p);
                }
                Some(id)
            }
            _ => None,
        };
        let now = self.stamp();
        let it = TaskItem {
            id: uuid::Uuid::now_v7().to_string(),
            title,
            notes,
            status: list,
            contexts: contexts(&req.contexts),
            project_id,
            energy,
            estimate_min: req.estimate_min.and_then(estimate),
            due,
            defer_until,
            waiting_on,
            waiting_person_id: None,
            inbox_id: None,
            created_at: now.clone(),
            updated_at: now,
            completed_at: None,
            planned_start: None,
            blocked_by: Vec::new(),
        };
        self.save(new_projects.clone(), vec![it.clone()]).await?;
        for p in &new_projects {
            self.events.project("created", p);
        }
        self.events.item("created", &it);
        Ok(it)
    }

    async fn existing_project(&self, id: &str) -> Result<Project> {
        let key = id.trim().to_string();
        self.store
            .call(move |db| db.get_project(&key))
            .await?
            .ok_or_else(|| TasksError::Invalid(format!("unknown project `{}`", id.trim())))
    }

    /// `PATCH /v1/tasks/{id}`.
    pub async fn patch(&self, id: &str, p: TaskPatch) -> Result<TaskItem> {
        self.gate()?;
        let _w = self.write.lock().await;
        let mut it = self.get(id).await?;
        if let Some(t) = &p.title {
            it.title = text(t, "title", MAX_TITLE_CHARS)?;
        }
        if let Some(n) = &p.notes {
            it.notes = optional(n, "notes", MAX_NOTES_CHARS)?;
        }
        if let Some(c) = &p.contexts {
            it.contexts = contexts(c);
        }
        if let Some(pid) = &p.project_id {
            it.project_id = if pid.trim().is_empty() {
                None
            } else {
                Some(self.existing_project(pid).await?.id)
            };
        }
        if let Some(e) = &p.energy {
            it.energy = energy(e)?;
        }
        if let Some(m) = p.estimate_min {
            it.estimate_min = estimate(m);
        }
        if let Some(d) = &p.due {
            it.due = self.date(d).await?;
        }
        if let Some(w) = &p.waiting_on {
            let w = optional(w, "waiting_on", MAX_PERSON_CHARS)?;
            if w.is_none() && it.status == "waiting" {
                return Err(TasksError::Invalid(
                    "a waiting item needs a person; move it to another list first".into(),
                ));
            }
            if w != it.waiting_on {
                it.waiting_person_id = None; // resolved again on save
            }
            it.waiting_on = w;
        }
        if let Some(pid) = &p.waiting_person_id {
            it.waiting_person_id = if pid.trim().is_empty() {
                None
            } else {
                let key = pid.trim().to_string();
                let found = self
                    .store
                    .call(move |db| Ok(db.resolve_person(&key)))
                    .await?;
                Some(found.ok_or_else(|| {
                    TasksError::Invalid(format!("unknown person `{}`", pid.trim()))
                })?)
            };
        }
        if let Some(ps) = &p.planned_start {
            it.planned_start = plan_day(ps, "planned_start")?;
        }
        it.updated_at = self.stamp();
        self.save(vec![], vec![it.clone()]).await?;
        self.events.item("updated", &it);
        Ok(it)
    }

    /// Replace the confirmed dependencies of an item (change add-gantt; the plan service
    /// checks them first). Returns the item before and after.
    pub async fn set_blocked_by(&self, id: &str, ids: Vec<String>) -> Result<(TaskItem, TaskItem)> {
        self.gate()?;
        let _w = self.write.lock().await;
        let before = self.get(id).await?;
        let mut it = before.clone();
        it.blocked_by = ids;
        it.updated_at = self.stamp();
        self.save(vec![], vec![it.clone()]).await?;
        self.events.item("updated", &it);
        Ok((before, it))
    }

    /// `DELETE /v1/tasks/{id}`.
    pub async fn delete(&self, id: &str) -> Result<()> {
        self.gate()?;
        let _w = self.write.lock().await;
        let key = id.to_string();
        if !self.store.call(move |db| db.delete_task(&key)).await? {
            return Err(not_found("task item", id));
        }
        self.events.deleted("item", id);
        Ok(())
    }

    /// Put an item back as it was before a change (undo, change undoable-actions), unless it
    /// changed again since (`expect_updated_at` is its time right after the change).
    pub async fn restore(&self, before: TaskItem, expect_updated_at: &str) -> Result<TaskItem> {
        let _w = self.write.lock().await;
        let now = self.get(&before.id).await?;
        if now.updated_at != expect_updated_at {
            return Err(TasksError::Conflict(format!(
                "task item {} changed after this action",
                before.id
            )));
        }
        let mut it = before;
        it.updated_at = self.stamp();
        self.save(vec![], vec![it.clone()]).await?;
        self.events.item("updated", &it);
        Ok(it)
    }

    /// Delete an item created by an action that is undone, unless it changed since.
    pub async fn delete_unchanged(&self, id: &str, expect_updated_at: &str) -> Result<()> {
        let now = self.get(id).await?;
        if now.updated_at != expect_updated_at {
            return Err(TasksError::Conflict(format!(
                "task item {id} changed after it was added"
            )));
        }
        self.delete(id).await
    }

    /// `POST /v1/tasks/{id}/complete`: idempotent for a done item.
    pub async fn complete(&self, id: &str) -> Result<Completed> {
        self.gate()?;
        let _w = self.write.lock().await;
        let mut it = self.get(id).await?;
        if it.status != "done" {
            let now = self.stamp();
            it.status = "done".into();
            it.completed_at = Some(now.clone());
            it.updated_at = now;
            self.save(vec![], vec![it.clone()]).await?;
            self.events.item("updated", &it);
        }
        let (project, project_stalled) = match &it.project_id {
            Some(pid) => {
                let key = pid.clone();
                let (p, items) = self
                    .store
                    .call(move |db| Ok((db.get_project(&key)?, db.project_tasks(&key)?)))
                    .await?;
                let stalled = p.as_ref().is_some_and(|p| lists::is_stalled(p, &items));
                (p, stalled)
            }
            None => (None, false),
        };
        Ok(Completed {
            item: it,
            project,
            project_stalled,
        })
    }

    /// `POST /v1/tasks/{id}/defer`.
    pub async fn defer(&self, id: &str, req: DeferRequest) -> Result<TaskItem> {
        self.gate()?;
        let _w = self.write.lock().await;
        let mut it = self.get(id).await?;
        if !["next", "waiting", "someday"].contains(&it.status.as_str()) {
            return Err(TasksError::Conflict(format!(
                "a {} item cannot be deferred; move it to next first",
                it.status
            )));
        }
        it.defer_until = self.date(req.until.as_deref().unwrap_or("")).await?;
        it.updated_at = self.stamp();
        self.save(vec![], vec![it.clone()]).await?;
        self.events.item("updated", &it);
        Ok(it)
    }

    /// `POST /v1/tasks/{id}/move`.
    pub async fn move_to(&self, id: &str, req: MoveRequest) -> Result<TaskItem> {
        self.gate()?;
        let list = one_of(&req.list, MOVE_LISTS, "list")?;
        let _w = self.write.lock().await;
        let mut it = self.get(id).await?;
        if let Some(w) = &req.waiting_on {
            let w = optional(w, "waiting_on", MAX_PERSON_CHARS)?.or(it.waiting_on.clone());
            if w != it.waiting_on {
                it.waiting_person_id = None;
            }
            it.waiting_on = w;
        }
        if list == "waiting" && it.waiting_on.is_none() {
            return Err(TasksError::Invalid(
                "moving to waiting needs `waiting_on` (the person)".into(),
            ));
        }
        it.status = list;
        it.completed_at = None;
        it.updated_at = self.stamp();
        self.save(vec![], vec![it.clone()]).await?;
        self.events.item("updated", &it);
        Ok(it)
    }

    /// `GET /v1/tasks?status=&context=&project_id=`.
    pub async fn list(
        &self,
        status: &str,
        context: Option<&str>,
        project_id: Option<&str>,
    ) -> Result<Vec<TaskItem>> {
        let s = list_status(status, TASK_STATUSES)?;
        let ctx = context.and_then(normalize_context);
        let pid = project_id.map(str::to_string);
        let items = self
            .store
            .call(move |db| db.list_tasks(s.as_deref()))
            .await?;
        Ok(items
            .into_iter()
            .filter(|it| ctx.as_ref().is_none_or(|c| it.contexts.contains(c)))
            .filter(|it| {
                pid.as_ref()
                    .is_none_or(|p| it.project_id.as_deref() == Some(p.as_str()))
            })
            .collect())
    }

    /// `GET /v1/projects?status=`.
    pub async fn projects(&self, status: &str) -> Result<Vec<Project>> {
        let s = list_status(status, PROJECT_STATUSES)?;
        Ok(self
            .store
            .call(move |db| db.list_projects(s.as_deref()))
            .await?)
    }

    /// `POST /v1/projects`.
    pub async fn create_project(&self, req: NewProject) -> Result<ProjectDetail> {
        self.gate()?;
        let _w = self.write.lock().await;
        let outcome = text(&req.outcome, "outcome", MAX_TITLE_CHARS)?;
        let status = one_of(
            req.status.as_deref().unwrap_or("active"),
            &["active", "someday"],
            "project status",
        )?;
        if let Some(p) = self.all_projects().await?.into_iter().find(|p| {
            (p.status == "active" || p.status == "someday") && same_outcome(&p.outcome, &outcome)
        }) {
            return Err(TasksError::Conflict(format!(
                "a project «{}» already exists ({})",
                p.outcome, p.id
            )));
        }
        let now = self.stamp();
        let project = Project {
            id: uuid::Uuid::now_v7().to_string(),
            outcome,
            status,
            created_at: now.clone(),
            updated_at: now.clone(),
            completed_at: None,
        };
        let mut items = Vec::new();
        if let Some(a) = &req.next_action
            && let Some(title) = optional(a, "next_action", MAX_TITLE_CHARS)?
        {
            let ctx: Vec<String> = req.context.iter().cloned().collect();
            items.push(TaskItem {
                id: uuid::Uuid::now_v7().to_string(),
                title,
                notes: None,
                status: "next".into(),
                contexts: contexts(&ctx),
                project_id: Some(project.id.clone()),
                energy: None,
                estimate_min: None,
                due: None,
                defer_until: None,
                waiting_on: None,
                waiting_person_id: None,
                inbox_id: None,
                created_at: now.clone(),
                updated_at: now.clone(),
                completed_at: None,
                planned_start: None,
                blocked_by: Vec::new(),
            });
        }
        self.save(vec![project.clone()], items.clone()).await?;
        self.events.project("created", &project);
        for it in &items {
            self.events.item("created", it);
        }
        Ok(ProjectDetail { project, items })
    }

    /// `GET /v1/projects/{id}`.
    pub async fn project(&self, id: &str) -> Result<ProjectDetail> {
        let project = self.get_project(id).await?;
        let key = id.to_string();
        let items = self.store.call(move |db| db.project_tasks(&key)).await?;
        Ok(ProjectDetail { project, items })
    }

    /// `PATCH /v1/projects/{id}`.
    pub async fn patch_project(&self, id: &str, p: ProjectPatch) -> Result<Project> {
        self.gate()?;
        let _w = self.write.lock().await;
        let mut project = self.get_project(id).await?;
        if let Some(o) = &p.outcome {
            let o = text(o, "outcome", MAX_TITLE_CHARS)?;
            if let Some(other) = self.all_projects().await?.into_iter().find(|x| {
                x.id != project.id
                    && (x.status == "active" || x.status == "someday")
                    && same_outcome(&x.outcome, &o)
            }) {
                return Err(TasksError::Conflict(format!(
                    "a project «{}» already exists ({})",
                    other.outcome, other.id
                )));
            }
            project.outcome = o;
        }
        if let Some(s) = &p.status {
            project.status = one_of(s, &["active", "someday", "dropped"], "project status")?;
            project.completed_at = None;
        }
        project.updated_at = self.stamp();
        self.save(vec![project.clone()], vec![]).await?;
        self.events.project("updated", &project);
        Ok(project)
    }

    /// `POST /v1/projects/{id}/complete`.
    pub async fn complete_project(
        &self,
        id: &str,
        req: ProjectCompleteRequest,
    ) -> Result<ProjectDetail> {
        self.gate()?;
        let _w = self.write.lock().await;
        let ProjectDetail {
            mut project,
            mut items,
        } = self.project(id).await?;
        let open: Vec<usize> = items
            .iter()
            .enumerate()
            .filter(|(_, it)| it.status == "next" || it.status == "waiting")
            .map(|(i, _)| i)
            .collect();
        if !open.is_empty() && !req.force {
            return Err(TasksError::Conflict(format!(
                "project «{}» has {} open item(s); complete them first or use `force`",
                project.outcome,
                open.len()
            )));
        }
        let now = self.stamp();
        let mut changed = Vec::new();
        for i in open {
            let it = &mut items[i];
            it.status = "done".into();
            it.completed_at = Some(now.clone());
            it.updated_at = now.clone();
            changed.push(it.clone());
        }
        if project.status != "done" {
            project.status = "done".into();
            project.completed_at = Some(now.clone());
            project.updated_at = now;
        }
        self.save(vec![project.clone()], changed.clone()).await?;
        for it in &changed {
            self.events.item("updated", it);
        }
        self.events.project("updated", &project);
        Ok(ProjectDetail { project, items })
    }

    /// `DELETE /v1/projects/{id}`: its items stay, without a project.
    pub async fn delete_project(&self, id: &str) -> Result<()> {
        self.gate()?;
        let _w = self.write.lock().await;
        let key = id.to_string();
        let linked = self.store.call(move |db| db.project_tasks(&key)).await?;
        let key = id.to_string();
        if !self.store.call(move |db| db.delete_project(&key)).await? {
            return Err(not_found("project", id));
        }
        self.events.deleted("project", id);
        for mut it in linked {
            it.project_id = None;
            self.events.item("updated", &it);
        }
        Ok(())
    }

    /// `GET /v1/lists/next`.
    pub async fn next_list(&self, context: Option<&str>, deferred: bool) -> Result<NextList> {
        let items = self.all_items().await?;
        let mut groups = lists::group_next(&items, &self.now(), deferred);
        if let Some(c) = context.and_then(normalize_context) {
            groups.retain(|g| g.context.as_deref() == Some(c.as_str()));
        }
        Ok(NextList { groups })
    }

    /// `GET /v1/lists/projects`.
    pub async fn project_rows(&self, status: &str) -> Result<ProjectRows> {
        let projects = self.projects(status).await?;
        let items = self.all_items().await?;
        Ok(ProjectRows {
            projects: lists::project_rows(&projects, &items),
        })
    }

    /// `GET /v1/lists/waiting`.
    pub async fn waiting(&self) -> Result<WaitingList> {
        let items = self.store.call(|db| db.list_tasks(Some("waiting"))).await?;
        Ok(WaitingList {
            items: lists::waiting_rows(&items, &self.now()),
        })
    }

    /// `GET /v1/lists/someday`.
    pub async fn someday(&self) -> Result<SomedayList> {
        let (items, projects) = self
            .store
            .call(|db| {
                Ok((
                    db.list_tasks(Some("someday"))?,
                    db.list_projects(Some("someday"))?,
                ))
            })
            .await?;
        Ok(SomedayList { items, projects })
    }

    /// Validated filters of a "what now" query.
    pub fn filters(q: &NowQuery) -> Result<NowFilters> {
        let mut cs = Vec::new();
        for c in &q.contexts {
            for part in c.split(',') {
                if let Some(c) = normalize_context(part)
                    && !cs.contains(&c)
                {
                    cs.push(c);
                }
            }
        }
        let time_min = match q.time.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            Some(t) => Some(lists::parse_minutes(t).map_err(TasksError::Invalid)?),
            None => None,
        };
        let energy = match q.energy.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            Some(e) => Some(energy(e)?.unwrap_or_default()),
            None => None,
        };
        Ok(NowFilters {
            contexts: cs,
            time_min,
            energy,
            limit: q.limit.unwrap_or(lists::NOW_DEFAULT),
        })
    }

    /// `GET /v1/now`.
    pub async fn what_now(&self, q: &NowQuery) -> Result<NowAnswer> {
        let f = Self::filters(q)?;
        let (items, projects) = self
            .store
            .call(|db| Ok((db.list_tasks(None)?, db.list_projects(None)?)))
            .await?;
        Ok(lists::rank(&items, &projects, f, &self.now()))
    }
}

fn list_status(status: &str, known: &[&str]) -> Result<Option<String>> {
    match status {
        "all" => Ok(None),
        s if known.contains(&s) => Ok(Some(s.to_string())),
        s => Err(TasksError::Invalid(format!(
            "unknown status `{s}`; expected all or one of: {}",
            known.join(", ")
        ))),
    }
}
