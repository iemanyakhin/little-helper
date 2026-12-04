//! The plan service (change add-gantt) and the flows service (change add-reflection-sankey):
//! loads the records [`crate::plan`] and [`crate::flows`] compute from, applies plan changes
//! with an «Отменить» entry in the undo log, keeps proposed dependencies and meeting rules,
//! and asks the brief model to phrase observations on computed flows.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use jiff::civil::Date;
use lh_core::i18n::Lang;
use lh_proto::calendar::CalendarEvent;
use lh_proto::goals::{Goal, KeyResultPatch};
use lh_proto::plan::{
    FlowObservations, FlowProject, FlowsView, KeyResultDate, LinkProposal, LinkRequest,
    MeetingRule, MeetingRules, Milestone, MilestonePatch, NewMeetingRule, NewMilestone,
    PlanChanged, PlanTaskChange, PlanView, UnassignedMeeting,
};
use lh_proto::{Project, TaskItem, TaskPatch};
use tokio::sync::Mutex;

use crate::calendar::Calendar;
use crate::flows::{self, Activity, ProjectMeta};
use crate::goals::{Goals, date_of};
use crate::people::People;
use crate::plan::{self, PlanGoalInput, PlanInput, PlanProjectInput};
use crate::store::undo::NewUndo;
use crate::store::{Store, StoreError};
use crate::tasks::{Tasks, TasksError, plan_day};
use crate::temporal::TimeCtx;
use crate::undo::{UNDO_WINDOW_MINUTES, UndoOp};

/// Calendar days around today the plan reads meetings for.
pub const MEETINGS_BACK_DAYS: i64 = 28;
pub const MEETINGS_AHEAD_DAYS: i64 = 120;
pub const MAX_MILESTONE_CHARS: usize = 200;
pub const MAX_RULE_CHARS: usize = 200;
pub const RULE_KINDS: &[&str] = &["title", "keyword", "attendee", "tag"];

#[derive(Debug, Clone, PartialEq)]
pub enum PlanError {
    Invalid(String),
    NotFound(String),
    /// `(code, message)`: `dependency_cycle`, `conflict`.
    Conflict(&'static str, String),
    ModuleDisabled,
    Internal(String),
}

impl PlanError {
    pub fn code(&self) -> &'static str {
        match self {
            PlanError::Invalid(_) => "invalid_request",
            PlanError::NotFound(_) => "not_found",
            PlanError::Conflict(c, _) => c,
            PlanError::ModuleDisabled => "module_disabled",
            PlanError::Internal(_) => "internal",
        }
    }
}

impl std::fmt::Display for PlanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlanError::Invalid(m)
            | PlanError::NotFound(m)
            | PlanError::Conflict(_, m)
            | PlanError::Internal(m) => f.write_str(m),
            PlanError::ModuleDisabled => f.write_str(
                "the productivity module is off; turn it on to see plans (lh module enable productivity)",
            ),
        }
    }
}

impl From<StoreError> for PlanError {
    fn from(e: StoreError) -> Self {
        PlanError::Internal(e.to_string())
    }
}

impl From<TasksError> for PlanError {
    fn from(e: TasksError) -> Self {
        match e {
            TasksError::Invalid(m) => PlanError::Invalid(m),
            TasksError::NotFound(m) => PlanError::NotFound(m),
            TasksError::Conflict(m) => PlanError::Conflict("conflict", m),
            TasksError::ModuleDisabled => PlanError::ModuleDisabled,
            TasksError::Internal(m) => PlanError::Internal(m),
        }
    }
}

impl From<crate::goals::GoalsError> for PlanError {
    fn from(e: crate::goals::GoalsError) -> Self {
        use crate::goals::GoalsError as G;
        match e {
            G::Invalid(m) => PlanError::Invalid(m),
            G::NotFound(m) => PlanError::NotFound(m),
            G::Conflict(m) => PlanError::Conflict("conflict", m),
            G::ModuleDisabled => PlanError::ModuleDisabled,
            other => PlanError::Internal(other.to_string()),
        }
    }
}

pub type Result<T, E = PlanError> = std::result::Result<T, E>;

/// Query of `GET /v1/flows` after parsing.
#[derive(Debug, Clone, Default)]
pub struct FlowQuery {
    pub period: String,
    /// Any day in the period (default today).
    pub date: Option<String>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub measure: String,
    pub view: String,
    pub compare: bool,
    /// Goal reflection: the goal whose share is stated.
    pub goal: Option<String>,
}

fn day_of(s: &str, field: &str) -> Result<Date> {
    plan_day(s, field)?
        .and_then(|d| d.parse().ok())
        .ok_or_else(|| PlanError::Invalid(format!("{field} is empty")))
}

/// Everything about the user's projects the plan and the flows map keys with.
struct Catalog {
    projects: Vec<Project>,
    /// outcome id → workspace id.
    links: HashMap<String, String>,
    /// workspace id → name.
    workspaces: Vec<(String, String)>,
    goals: Vec<Goal>,
}

impl Catalog {
    /// The flow key of a task project: its workspace when linked.
    fn key_of_outcome(&self, pid: &str) -> String {
        match self.links.get(pid) {
            Some(w) => format!("ws:{w}"),
            None => format!("tp:{pid}"),
        }
    }

    fn metas(&self) -> Vec<ProjectMeta> {
        let mut out: Vec<ProjectMeta> = Vec::new();
        for (id, name) in &self.workspaces {
            out.push(ProjectMeta {
                key: format!("ws:{id}"),
                name: name.clone(),
                area: None,
                goals: vec![],
            });
        }
        for p in &self.projects {
            if !self.links.contains_key(&p.id) && p.status != "dropped" {
                out.push(ProjectMeta {
                    key: format!("tp:{}", p.id),
                    name: p.outcome.clone(),
                    area: None,
                    goals: vec![],
                });
            }
        }
        for g in self.goals.iter().filter(|g| g.status != "dropped") {
            for pid in &g.project_ids {
                let key = self.key_of_outcome(pid);
                if let Some(m) = out.iter_mut().find(|m| m.key == key) {
                    if !m.goals.contains(&g.id) {
                        m.goals.push(g.id.clone());
                    }
                    if m.area.is_none() {
                        m.area = Some(g.area.clone());
                    }
                }
            }
        }
        out
    }
}

pub struct Plans {
    store: Store,
    time: Arc<TimeCtx>,
    tasks: Arc<Tasks>,
    goals: Arc<Goals>,
    calendar: Arc<Calendar>,
    people: Arc<People>,
    write: Mutex<()>,
}

impl Plans {
    pub fn new(
        store: Store,
        time: Arc<TimeCtx>,
        tasks: Arc<Tasks>,
        goals: Arc<Goals>,
        calendar: Arc<Calendar>,
        people: Arc<People>,
    ) -> Plans {
        Plans {
            store,
            time,
            tasks,
            goals,
            calendar,
            people,
            write: Mutex::new(()),
        }
    }

    fn gate(&self) -> Result<()> {
        if self.tasks.module_enabled() {
            Ok(())
        } else {
            Err(PlanError::ModuleDisabled)
        }
    }

    fn lang(&self) -> Lang {
        self.time.settings.current().ui.language
    }

    fn today(&self) -> Date {
        self.time.now().date()
    }

    async fn catalog(&self) -> Result<Catalog> {
        Ok(self
            .store
            .call(|db| {
                Ok(Catalog {
                    projects: db.list_projects(None)?,
                    links: db.outcome_links()?.into_iter().collect(),
                    workspaces: db
                        .list_workspaces()?
                        .into_iter()
                        .map(|w| (w.id, w.name))
                        .collect(),
                    goals: db.list_goals(None)?,
                })
            })
            .await?)
    }

    async fn events(&self, from: Date, to: Date) -> (Vec<CalendarEvent>, bool) {
        let c = crate::brief::range_calendar(&self.calendar, &self.time, from, to, false).await;
        (c.events, c.stale)
    }

    async fn rules(&self) -> Result<Vec<MeetingRule>> {
        Ok(self.store.call(|db| db.meeting_rules()).await?)
    }

    /// `GET /v1/plan?workspace=|project=|goal=`.
    pub async fn view(&self, scope: &str, id: &str) -> Result<PlanView> {
        self.gate()?;
        let cat = self.catalog().await?;
        let lang = self.lang();
        let today = self.today();
        let (title, project_ids, goal_ids, keys): (String, Vec<String>, Vec<String>, Vec<String>) =
            match scope {
                "workspace" => {
                    let name = cat
                        .workspaces
                        .iter()
                        .find(|(w, _)| w == id)
                        .map(|(_, n)| n.clone())
                        .ok_or_else(|| PlanError::NotFound(format!("project {id} not found")))?;
                    let outs: Vec<String> = cat
                        .links
                        .iter()
                        .filter(|(_, w)| *w == id)
                        .map(|(p, _)| p.clone())
                        .collect();
                    let mut outs = outs;
                    outs.sort();
                    let goals = cat
                        .goals
                        .iter()
                        .filter(|g| g.project_ids.iter().any(|p| outs.contains(p)))
                        .map(|g| g.id.clone())
                        .collect();
                    let mut keys = vec![format!("ws:{id}")];
                    keys.extend(outs.iter().map(|p| format!("tp:{p}")));
                    (name, outs, goals, keys)
                }
                "project" => {
                    let p =
                        cat.projects.iter().find(|p| p.id == id).ok_or_else(|| {
                            PlanError::NotFound(format!("outcome {id} not found"))
                        })?;
                    let goals = cat
                        .goals
                        .iter()
                        .filter(|g| g.project_ids.iter().any(|x| x == id))
                        .map(|g| g.id.clone())
                        .collect();
                    (
                        p.outcome.clone(),
                        vec![p.id.clone()],
                        goals,
                        vec![cat.key_of_outcome(id), format!("tp:{id}")],
                    )
                }
                "goal" => {
                    let g = cat
                        .goals
                        .iter()
                        .find(|g| g.id == id)
                        .ok_or_else(|| PlanError::NotFound(format!("goal {id} not found")))?;
                    let keys = g
                        .project_ids
                        .iter()
                        .flat_map(|p| [cat.key_of_outcome(p), format!("tp:{p}")])
                        .collect();
                    (
                        g.title.clone(),
                        g.project_ids.clone(),
                        vec![g.id.clone()],
                        keys,
                    )
                }
                other => {
                    return Err(PlanError::Invalid(format!(
                        "unknown plan scope `{other}` (workspace, project, goal)"
                    )));
                }
            };
        let gid = goal_ids.clone();
        let pids = project_ids.clone();
        let (projects_in, goals_in, all, proposals) = self
            .store
            .call(move |db| {
                let mut ps = Vec::new();
                for pid in &pids {
                    if let Some(p) = db.get_project(pid)? {
                        ps.push(PlanProjectInput {
                            items: db.project_tasks(pid)?,
                            milestones: db.project_milestones(pid)?,
                            project: p,
                        });
                    }
                }
                let mut gs = Vec::new();
                for g in &gid {
                    if let Some(goal) = db.get_goal(g)? {
                        gs.push(PlanGoalInput {
                            key_results: db.goal_key_results(g)?,
                            goal,
                        });
                    }
                }
                Ok((ps, gs, db.list_tasks(None)?, db.link_proposals()?))
            })
            .await?;
        let mut projects_in = projects_in;
        // a goal's next action outside its projects gets its own row group
        if scope == "goal"
            && let Some(na) = goals_in.first().and_then(|g| g.goal.next_action_id.clone())
            && !projects_in
                .iter()
                .any(|p| p.items.iter().any(|i| i.id == na))
            && let Some(item) = all.iter().find(|i| i.id == na)
        {
            projects_in.push(PlanProjectInput {
                project: Project {
                    id: String::new(),
                    outcome: match lang {
                        Lang::Ru => "Следующий шаг".into(),
                        Lang::En => "Next action".into(),
                    },
                    status: "active".into(),
                    created_at: item.created_at.clone(),
                    updated_at: item.updated_at.clone(),
                    completed_at: None,
                },
                items: vec![item.clone()],
                milestones: vec![],
            });
        }
        let from = plan::shift(&today.to_string(), -MEETINGS_BACK_DAYS)
            .and_then(|s| s.parse().ok())
            .unwrap_or(today);
        let to = plan::shift(&today.to_string(), MEETINGS_AHEAD_DAYS)
            .and_then(|s| s.parse().ok())
            .unwrap_or(today);
        let (events, stale) = self.events(from, to).await;
        let rules = self.rules().await?;
        let metas = cat.metas();
        let meetings: Vec<CalendarEvent> = events
            .iter()
            .filter(|e| {
                flows::bind_meeting(e, &rules, &metas).is_some_and(|b| keys.contains(&b.project))
            })
            .cloned()
            .collect();
        let settings = self.time.settings.current();
        let prefs = self.time.prefs().await;
        let zone = self.time.zone();
        let input = PlanInput {
            scope,
            id,
            title: &title,
            projects: &projects_in,
            goals: &goals_in,
            meetings: &meetings,
            all_meetings: &events,
            all: &all,
            proposals: &proposals,
            today,
            zone: &zone,
            capacity_h: f64::from(settings.nudges.weekly_capacity_h),
            week_start: prefs.week_start.index(),
            lang,
        };
        let mut v = plan::compute(&input);
        v.projects.retain(|p| !p.id.is_empty());
        v.calendar_stale = stale;
        Ok(v)
    }

    fn summary_moved(&self, it: &TaskItem) -> String {
        let lang = self.lang();
        let when = match (
            &it.planned_start,
            it.due.as_ref().and_then(|d| d.value.clone()),
        ) {
            (Some(s), Some(d)) => format!("{s} – {}", &d[..d.len().min(10)]),
            (Some(s), None) => s.clone(),
            (None, Some(d)) => d[..d.len().min(10)].to_string(),
            (None, None) => "—".into(),
        };
        match lang {
            Lang::Ru => format!("Перенёс «{}»: {when}", it.title),
            Lang::En => format!("Moved “{}”: {when}", it.title),
        }
    }

    async fn record(&self, tool: &str, summary: &str, op: &UndoOp) -> Result<String> {
        let n = NewUndo {
            thread_id: String::new(),
            turn_id: String::new(),
            call_id: String::new(),
            tool: tool.into(),
            summary: summary.into(),
            op: serde_json::to_string(op).map_err(|e| PlanError::Internal(e.to_string()))?,
            window_us: UNDO_WINDOW_MINUTES * 60 * 1_000_000,
        };
        Ok(self.store.call(move |db| db.insert_undo(&n)).await?.id)
    }

    async fn warnings_of(&self, id: &str) -> Result<Vec<String>> {
        let all = self.store.call(|db| db.list_tasks(None)).await?;
        let Some(it) = all.iter().find(|t| t.id == id) else {
            return Ok(vec![]);
        };
        let zone = self.time.zone();
        let today = self.today();
        let open = |t: &TaskItem| t.status == "next" || t.status == "waiting";
        let mut w = Vec::new();
        if !open(it) {
            return Ok(w);
        }
        let start = plan::task_span(it, today, &zone).map(|s| s.0);
        let mut before = false;
        for d in &it.blocked_by {
            if let Some(b) = all.iter().find(|t| &t.id == d).filter(|b| open(b)) {
                if !w.contains(&"blocked".to_string()) {
                    w.push("blocked".to_string());
                }
                if let (Some(s), Some((_, e, ..))) = (start, plan::task_span(b, today, &zone))
                    && e >= s
                {
                    before = true;
                }
            }
        }
        if before {
            w.push("starts_before_blocker".into());
        }
        Ok(w)
    }

    /// `PATCH /v1/plan/tasks/{id}`: a drag, a key press or the table sets new dates.
    pub async fn change_task(&self, id: &str, c: PlanTaskChange) -> Result<PlanChanged> {
        self.gate()?;
        let _w = self.write.lock().await;
        if c.planned_start.is_none() && c.due.is_none() {
            return Err(PlanError::Invalid(
                "nothing to change: planned_start or due".into(),
            ));
        }
        let before = self.tasks.get(id).await?;
        if before.status != "next" && before.status != "waiting" {
            return Err(PlanError::Invalid(format!(
                "only open items move on the plan; «{}» is {}",
                before.title, before.status
            )));
        }
        if let Some(s) = &c.planned_start {
            plan_day(s, "planned_start")?;
        }
        if let Some(d) = &c.due {
            plan_day(d, "due")?;
        }
        if let (Some(s), Some(d)) = (&c.planned_start, &c.due)
            && !s.is_empty()
            && !d.is_empty()
            && d < s
        {
            return Err(PlanError::Invalid(
                "the due date is before the start".into(),
            ));
        }
        let after = self
            .tasks
            .patch(
                id,
                TaskPatch {
                    planned_start: c.planned_start.clone(),
                    due: c.due.clone(),
                    ..TaskPatch::default()
                },
            )
            .await?;
        let summary = self.summary_moved(&after);
        let undo_id = self
            .record(
                "plan_move",
                &summary,
                &UndoOp::TaskRestore {
                    before: Box::new(before),
                    updated_at: after.updated_at.clone(),
                },
            )
            .await?;
        Ok(PlanChanged {
            summary,
            undo_id: Some(undo_id),
            warnings: self.warnings_of(id).await?,
            task: Some(after),
        })
    }

    /// `POST /v1/plan/links`: «`task_id` waits for `blocked_by`»; a loop is refused.
    pub async fn add_link(&self, r: LinkRequest) -> Result<PlanChanged> {
        self.gate()?;
        let _w = self.write.lock().await;
        let it = self.tasks.get(&r.task_id).await?;
        let blocker = self.tasks.get(&r.blocked_by).await?;
        let all = self.store.call(|db| db.list_tasks(None)).await?;
        if plan::would_cycle(&all, &it.id, &blocker.id) {
            return Err(PlanError::Conflict(
                "dependency_cycle",
                format!(
                    "«{}» cannot wait for «{}»: that closes a loop of dependencies",
                    it.title, blocker.title
                ),
            ));
        }
        let (t, b) = (it.id.clone(), blocker.id.clone());
        self.store
            .call(move |db| db.delete_link_proposal(&t, &b))
            .await?;
        let lang = self.lang();
        let summary = match lang {
            Lang::Ru => format!("«{}» ждёт «{}»", it.title, blocker.title),
            Lang::En => format!("“{}” waits for “{}”", it.title, blocker.title),
        };
        if it.blocked_by.contains(&blocker.id) {
            return Ok(PlanChanged {
                summary,
                undo_id: None,
                warnings: self.warnings_of(&it.id).await?,
                task: Some(it),
            });
        }
        let mut ids = it.blocked_by.clone();
        ids.push(blocker.id.clone());
        let (before, after) = self.tasks.set_blocked_by(&it.id, ids).await?;
        let undo_id = self
            .record(
                "plan_link",
                &summary,
                &UndoOp::TaskRestore {
                    before: Box::new(before),
                    updated_at: after.updated_at.clone(),
                },
            )
            .await?;
        Ok(PlanChanged {
            summary,
            undo_id: Some(undo_id),
            warnings: self.warnings_of(&after.id).await?,
            task: Some(after),
        })
    }

    /// `DELETE /v1/plan/links`.
    pub async fn remove_link(&self, r: LinkRequest) -> Result<PlanChanged> {
        self.gate()?;
        let _w = self.write.lock().await;
        let it = self.tasks.get(&r.task_id).await?;
        if !it.blocked_by.contains(&r.blocked_by) {
            return Err(PlanError::NotFound(format!(
                "«{}» does not wait for {}",
                it.title, r.blocked_by
            )));
        }
        let ids: Vec<String> = it
            .blocked_by
            .iter()
            .filter(|x| **x != r.blocked_by)
            .cloned()
            .collect();
        let (before, after) = self.tasks.set_blocked_by(&it.id, ids).await?;
        let summary = match self.lang() {
            Lang::Ru => format!("Убрал зависимость «{}»", it.title),
            Lang::En => format!("Removed a dependency of “{}”", it.title),
        };
        let undo_id = self
            .record(
                "plan_unlink",
                &summary,
                &UndoOp::TaskRestore {
                    before: Box::new(before),
                    updated_at: after.updated_at.clone(),
                },
            )
            .await?;
        Ok(PlanChanged {
            summary,
            undo_id: Some(undo_id),
            warnings: self.warnings_of(&after.id).await?,
            task: Some(after),
        })
    }

    /// `POST /v1/plan/links/proposals`: a dependency the model inferred; shown dashed until the
    /// user confirms it.
    pub async fn propose_link(&self, p: LinkProposal) -> Result<LinkProposal> {
        self.gate()?;
        let it = self.tasks.get(&p.task_id).await?;
        let b = self.tasks.get(&p.blocked_by).await?;
        if it.blocked_by.contains(&b.id) {
            return Err(PlanError::Conflict(
                "conflict",
                format!("«{}» already waits for «{}»", it.title, b.title),
            ));
        }
        let all = self.store.call(|db| db.list_tasks(None)).await?;
        if plan::would_cycle(&all, &it.id, &b.id) {
            return Err(PlanError::Conflict(
                "dependency_cycle",
                format!(
                    "«{}» cannot wait for «{}»: that closes a loop",
                    it.title, b.title
                ),
            ));
        }
        let reason = p
            .reason
            .as_deref()
            .map(|r| r.trim().chars().take(300).collect::<String>())
            .filter(|r| !r.is_empty());
        let saved = LinkProposal {
            task_id: it.id,
            blocked_by: b.id,
            reason,
        };
        let now = self.store.db().stamp();
        let s = saved.clone();
        self.store
            .call(move |db| db.put_link_proposal(&s, &now))
            .await?;
        Ok(saved)
    }

    /// `POST /v1/plan/links/proposals/reject`.
    pub async fn reject_link(&self, r: LinkRequest) -> Result<()> {
        self.gate()?;
        if !self
            .store
            .call(move |db| db.delete_link_proposal(&r.task_id, &r.blocked_by))
            .await?
        {
            return Err(PlanError::NotFound("no such proposed dependency".into()));
        }
        Ok(())
    }

    fn ms_title(t: &str) -> Result<String> {
        let t = t.trim();
        if t.is_empty() {
            return Err(PlanError::Invalid("a milestone needs a title".into()));
        }
        Ok(t.chars().take(MAX_MILESTONE_CHARS).collect())
    }

    /// `POST /v1/plan/milestones`.
    pub async fn add_milestone(&self, m: NewMilestone) -> Result<Milestone> {
        self.gate()?;
        let pid = m.project_id.clone();
        if self
            .store
            .call(move |db| db.get_project(&pid))
            .await?
            .is_none()
        {
            return Err(PlanError::Invalid(format!(
                "unknown outcome `{}`",
                m.project_id
            )));
        }
        let date = day_of(&m.date, "date")?;
        let now = self.store.db().stamp();
        let ms = Milestone {
            id: uuid::Uuid::now_v7().to_string(),
            project_id: m.project_id,
            title: Self::ms_title(&m.title)?,
            date: date.to_string(),
            done_at: None,
            created_at: now.clone(),
            updated_at: now,
        };
        let s = ms.clone();
        self.store.call(move |db| db.put_milestone(&s)).await?;
        Ok(ms)
    }

    async fn milestone(&self, id: &str) -> Result<Milestone> {
        let key = id.to_string();
        self.store
            .call(move |db| db.get_milestone(&key))
            .await?
            .ok_or_else(|| PlanError::NotFound(format!("milestone {id} not found")))
    }

    /// `PATCH /v1/plan/milestones/{id}` (a drag moves the date: «Сделано · Отменить»).
    pub async fn patch_milestone(&self, id: &str, p: MilestonePatch) -> Result<PlanChanged> {
        self.gate()?;
        let _w = self.write.lock().await;
        let before = self.milestone(id).await?;
        let mut m = before.clone();
        if let Some(t) = &p.title {
            m.title = Self::ms_title(t)?;
        }
        if let Some(d) = &p.date {
            m.date = day_of(d, "date")?.to_string();
        }
        if let Some(done) = p.done {
            m.done_at = if done {
                m.done_at.or_else(|| Some(self.store.db().stamp()))
            } else {
                None
            };
        }
        m.updated_at = self.store.db().stamp();
        let s = m.clone();
        self.store.call(move |db| db.put_milestone(&s)).await?;
        let summary = match self.lang() {
            Lang::Ru => format!("Веха «{}»: {}", m.title, m.date),
            Lang::En => format!("Milestone “{}”: {}", m.title, m.date),
        };
        let undo_id = self
            .record(
                "plan_milestone",
                &summary,
                &UndoOp::MilestoneRestore {
                    before: Box::new(before),
                    updated_at: m.updated_at.clone(),
                },
            )
            .await?;
        Ok(PlanChanged {
            summary,
            undo_id: Some(undo_id),
            task: None,
            warnings: vec![],
        })
    }

    pub async fn delete_milestone(&self, id: &str) -> Result<PlanChanged> {
        self.gate()?;
        let m = self.milestone(id).await?;
        let key = id.to_string();
        self.store.call(move |db| db.delete_milestone(&key)).await?;
        let summary = match self.lang() {
            Lang::Ru => format!("Удалил веху «{}»", m.title),
            Lang::En => format!("Deleted milestone “{}”", m.title),
        };
        let undo_id = self
            .record(
                "plan_milestone_delete",
                &summary,
                &UndoOp::MilestoneRecreate {
                    milestone: Box::new(m),
                },
            )
            .await?;
        Ok(PlanChanged {
            summary,
            undo_id: Some(undo_id),
            task: None,
            warnings: vec![],
        })
    }

    /// Undo of a milestone change, unless it changed again.
    pub async fn restore_milestone(&self, before: Milestone, expect: &str) -> Result<()> {
        let now = self.milestone(&before.id).await?;
        if now.updated_at != expect {
            return Err(PlanError::Conflict(
                "conflict",
                format!("milestone «{}» changed after this action", now.title),
            ));
        }
        self.store.call(move |db| db.put_milestone(&before)).await?;
        Ok(())
    }

    pub async fn recreate_milestone(&self, m: Milestone) -> Result<()> {
        let pid = m.project_id.clone();
        if self
            .store
            .call(move |db| db.get_project(&pid))
            .await?
            .is_none()
        {
            return Err(PlanError::Conflict(
                "conflict",
                "the outcome of this milestone is gone".into(),
            ));
        }
        self.store.call(move |db| db.put_milestone(&m)).await?;
        Ok(())
    }

    /// `PATCH /v1/plan/key-results/{id}`: the key result's own target date.
    pub async fn set_kr_date(&self, kr: &str, d: KeyResultDate) -> Result<PlanChanged> {
        self.gate()?;
        let _w = self.write.lock().await;
        let key = kr.to_string();
        let goal_id = self
            .store
            .call(move |db| db.key_result_goal(&key))
            .await?
            .ok_or_else(|| PlanError::NotFound(format!("key result {kr} not found")))?;
        let (gid, k) = (goal_id.clone(), kr.to_string());
        let before = self
            .store
            .call(move |db| db.goal_key_results(&gid))
            .await?
            .into_iter()
            .find(|x| x.id == k)
            .ok_or_else(|| PlanError::NotFound(format!("key result {kr} not found")))?;
        let detail = self
            .goals
            .patch_key_result(
                &goal_id,
                kr,
                KeyResultPatch {
                    due_date: Some(d.due_date.clone()),
                    ..KeyResultPatch::default()
                },
            )
            .await?;
        let after = detail
            .key_results
            .iter()
            .find(|x| x.kr.id == kr)
            .map(|x| x.kr.clone())
            .ok_or_else(|| PlanError::Internal("key result vanished".into()))?;
        let summary = match self.lang() {
            Lang::Ru => format!(
                "Срок «{}»: {}",
                after.title,
                after.due_date.as_deref().unwrap_or("как у цели")
            ),
            Lang::En => format!(
                "Target of “{}”: {}",
                after.title,
                after.due_date.as_deref().unwrap_or("the goal's")
            ),
        };
        let undo_id = self
            .record(
                "plan_key_result",
                &summary,
                &UndoOp::KeyResultDateRestore {
                    goal_id,
                    kr_id: kr.to_string(),
                    before: before.due_date.clone(),
                    updated_at: after.updated_at.clone(),
                },
            )
            .await?;
        Ok(PlanChanged {
            summary,
            undo_id: Some(undo_id),
            task: None,
            warnings: vec![],
        })
    }

    pub async fn restore_kr_date(
        &self,
        goal_id: &str,
        kr: &str,
        before: Option<String>,
        expect: &str,
    ) -> Result<()> {
        let (g, k) = (goal_id.to_string(), kr.to_string());
        let now = self
            .store
            .call(move |db| db.goal_key_results(&g))
            .await?
            .into_iter()
            .find(|x| x.id == k)
            .ok_or_else(|| PlanError::Conflict("conflict", "the key result is gone".into()))?;
        if now.updated_at != expect {
            return Err(PlanError::Conflict(
                "conflict",
                format!("key result «{}» changed after this action", now.title),
            ));
        }
        self.goals
            .patch_key_result(
                goal_id,
                kr,
                KeyResultPatch {
                    due_date: Some(before.unwrap_or_default()),
                    ..KeyResultPatch::default()
                },
            )
            .await?;
        Ok(())
    }

    // ------------------------------------------------------------------ flows

    /// Activities of `from..=to` with their project keys.
    async fn activities(
        &self,
        cat: &Catalog,
        from: Date,
        to: Date,
    ) -> Result<(Vec<Activity>, Vec<UnassignedMeeting>, bool)> {
        let zone = self.time.zone();
        let tasks = self.store.call(|db| db.list_tasks(Some("done"))).await?;
        let mut out = Vec::new();
        for t in &tasks {
            let Some(d) = t.completed_at.as_deref().and_then(|c| date_of(c, &zone)) else {
                continue;
            };
            if d < from || d > to {
                continue;
            }
            out.push(Activity {
                kind: "tasks",
                project: t.project_id.as_deref().map(|p| cat.key_of_outcome(p)),
                goal: None,
                hours: f64::from(t.estimate_min.unwrap_or(flows::DEFAULT_TASK_MIN)) / 60.0,
                count: 1,
            });
        }
        // meetings
        let (events, stale) = self
            .events(
                from,
                plan::shift(&to.to_string(), 1)
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(to),
            )
            .await;
        let rules = self.rules().await?;
        let metas = cat.metas();
        let mut unassigned = Vec::new();
        for e in &events {
            let Some((d, h)) = plan::meeting_hours(e) else {
                continue;
            };
            if d < from || d > to {
                continue;
            }
            let bound = flows::bind_meeting(e, &rules, &metas);
            if bound.is_none() {
                unassigned.push(UnassignedMeeting {
                    key: crate::people::event_key(e),
                    title: e.title.clone(),
                    date: d.to_string(),
                    minutes: flows::meeting_minutes(e),
                    attendees: e.attendees.len() as u32,
                    suggestions: flows::suggest(e, &metas),
                });
            }
            out.push(Activity {
                kind: "meetings",
                project: bound.map(|b| b.project),
                goal: None,
                hours: h,
                count: 1,
            });
        }
        // chats: one per thread and day with the user's messages
        let start = lh_calendar::day_start(from, &zone);
        let end_day = plan::shift(&to.to_string(), 1)
            .and_then(|s| s.parse::<Date>().ok())
            .unwrap_or(to);
        let end = lh_calendar::day_start(end_day, &zone);
        let (f, t) = (
            crate::store::format_ts(start.as_microsecond()),
            crate::store::format_ts(end.as_microsecond()),
        );
        let chats = self.store.call(move |db| db.chat_activity(&f, &t)).await?;
        let mut seen: HashSet<(String, Date)> = HashSet::new();
        for c in chats {
            let Some(d) = date_of(&c.ts, &zone) else {
                continue;
            };
            if !seen.insert((c.thread_id.clone(), d)) {
                continue;
            }
            let project = c
                .workspace_id
                .map(|w| format!("ws:{w}"))
                .or_else(|| c.project_id.as_deref().map(|p| cat.key_of_outcome(p)));
            out.push(Activity {
                kind: "chats",
                project,
                goal: None,
                hours: 0.0,
                count: 1,
            });
        }
        // goal check-ins
        let (fs, ts) = (from.to_string(), to.to_string());
        let checkins = self
            .store
            .call(move |db| db.checkins_between(&fs, &ts))
            .await?;
        for c in checkins {
            let project = cat
                .goals
                .iter()
                .find(|g| g.id == c.goal_id)
                .and_then(|g| g.project_ids.first())
                .map(|p| cat.key_of_outcome(p));
            out.push(Activity {
                kind: "checkins",
                project,
                goal: Some(c.goal_id),
                hours: 0.0,
                count: 1,
            });
        }
        // contacts with people: counted, never named
        match self
            .people
            .interaction_dates(&from.to_string(), &to.to_string())
            .await
        {
            Ok(dates) => {
                for _ in dates {
                    out.push(Activity {
                        kind: "contacts",
                        project: None,
                        goal: None,
                        hours: 0.0,
                        count: 1,
                    });
                }
            }
            Err(e) => tracing::warn!("flows: interactions unreadable: {e}"),
        }
        Ok((out, unassigned, stale))
    }

    fn validate_query(q: &FlowQuery) -> Result<()> {
        use lh_proto::plan::{FLOW_MEASURES, FLOW_PERIODS, FLOW_VIEWS};
        if !FLOW_PERIODS.contains(&q.period.as_str()) {
            return Err(PlanError::Invalid(format!(
                "unknown period `{}` (week, month, quarter, cycle, custom)",
                q.period
            )));
        }
        if !FLOW_MEASURES.contains(&q.measure.as_str()) {
            return Err(PlanError::Invalid(format!(
                "unknown measure `{}` (hours, count)",
                q.measure
            )));
        }
        if !FLOW_VIEWS.contains(&q.view.as_str()) {
            return Err(PlanError::Invalid(format!(
                "unknown view `{}` (activity, goal)",
                q.view
            )));
        }
        Ok(())
    }

    /// `GET /v1/flows`.
    pub async fn flows(&self, q: &FlowQuery) -> Result<FlowsView> {
        self.gate()?;
        Self::validate_query(q)?;
        let lang = self.lang();
        let anchor = match &q.date {
            Some(d) => day_of(d, "date")?,
            None => self.today(),
        };
        let custom = match (&q.from, &q.to) {
            (Some(f), Some(t)) => Some((day_of(f, "from")?, day_of(t, "to")?)),
            _ => None,
        };
        let cat = self.catalog().await?;
        // the 12-week cycle starts with the earliest active twelve_week goal
        let cycle_start = cat
            .goals
            .iter()
            .filter(|g| g.framework == "twelve_week" && g.status == "active")
            .filter_map(|g| g.start_date.parse::<Date>().ok())
            .min();
        let prefs = self.time.prefs().await;
        let (from, to) = flows::period_range(
            &q.period,
            anchor,
            prefs.week_start.index(),
            custom,
            cycle_start,
        )
        .map_err(PlanError::Invalid)?;
        let metas = cat.metas();
        let goals: BTreeMap<String, String> = cat
            .goals
            .iter()
            .filter(|g| g.status != "dropped")
            .map(|g| (g.id.clone(), g.title.clone()))
            .collect();
        let (acts, unassigned, stale) = self.activities(&cat, from, to).await?;
        let current = flows::compute(&flows::FlowsInput {
            period: &q.period,
            from,
            to,
            measure: &q.measure,
            view: &q.view,
            activities: &acts,
            projects: &metas,
            goals: &goals,
            lang,
        });
        let previous = if q.compare {
            let (pf, pt) = flows::previous_range(&q.period, from, to);
            let (pacts, _, _) = self.activities(&cat, pf, pt).await?;
            Some(flows::compute(&flows::FlowsInput {
                period: &q.period,
                from: pf,
                to: pt,
                measure: &q.measure,
                view: &q.view,
                activities: &pacts,
                projects: &metas,
                goals: &goals,
                lang,
            }))
        } else {
            None
        };
        Ok(FlowsView {
            current,
            previous,
            unassigned,
            projects: metas
                .into_iter()
                .map(|m| FlowProject {
                    key: m.key,
                    name: m.name,
                })
                .collect(),
            calendar_stale: stale,
        })
    }

    /// `POST /v1/flows/observations`: the model phrases observations on the computed flows;
    /// a failure or an invented number gives the plain text.
    pub async fn observe(&self, q: &FlowQuery) -> Result<FlowObservations> {
        let v = self.flows(q).await?;
        let lang = self.lang();
        let facts =
            flows::observation_facts(&v.current, v.previous.as_ref(), q.goal.as_deref(), lang);
        let plain = flows::observation_plain(&v.current, v.previous.as_ref(), lang);
        if v.current.total <= 0.0 {
            return Ok(FlowObservations {
                text: plain,
                source: "template".into(),
                fallback: Some("no activity".into()),
            });
        }
        let tone = crate::brief::tone_style(self.time.settings.current().nudges.tone);
        let (_, phrased) =
            crate::brief::phrase_with(&self.time, &flows::observation_prompt(tone, lang), &facts)
                .await;
        Ok(match phrased {
            Ok(text) => FlowObservations {
                text,
                source: "model".into(),
                fallback: None,
            },
            Err(why) => {
                tracing::info!("flows: plain observation used: {why}");
                FlowObservations {
                    text: plain,
                    source: "template".into(),
                    fallback: Some(why),
                }
            }
        })
    }

    pub async fn list_rules(&self) -> Result<MeetingRules> {
        Ok(MeetingRules {
            rules: self.rules().await?,
        })
    }

    /// `POST /v1/flows/rules` («Привязать»: the rule is remembered).
    pub async fn add_rule(&self, r: NewMeetingRule) -> Result<MeetingRule> {
        self.gate()?;
        if !RULE_KINDS.contains(&r.kind.as_str()) {
            return Err(PlanError::Invalid(format!(
                "unknown rule kind `{}` (title, keyword, attendee, tag)",
                r.kind
            )));
        }
        let mut value = flows::normalize(&r.value);
        if r.kind == "tag" {
            value = value.trim_start_matches('#').to_string();
        }
        if value.is_empty() || value.chars().count() > MAX_RULE_CHARS {
            return Err(PlanError::Invalid(format!(
                "a rule value has 1 to {MAX_RULE_CHARS} characters"
            )));
        }
        let cat = self.catalog().await?;
        if !cat.metas().iter().any(|m| m.key == r.project) {
            return Err(PlanError::Invalid(format!(
                "unknown project `{}`",
                r.project
            )));
        }
        let rule = MeetingRule {
            id: uuid::Uuid::now_v7().to_string(),
            kind: r.kind,
            value,
            project: r.project,
            created_at: self.store.db().stamp(),
        };
        let s = rule.clone();
        self.store.call(move |db| db.put_meeting_rule(&s)).await?;
        Ok(rule)
    }

    pub async fn delete_rule(&self, id: &str) -> Result<()> {
        let key = id.to_string();
        if !self
            .store
            .call(move |db| db.delete_meeting_rule(&key))
            .await?
        {
            return Err(PlanError::NotFound(format!("rule {id} not found")));
        }
        Ok(())
    }
}
