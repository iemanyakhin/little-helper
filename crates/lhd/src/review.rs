//! The weekly review (spec: weekly-review; add-tasks-weekly-review design; concept §5.13
//! step 4, scenario 10).
//!
//! Code computes every step from the lists, the calendar cache and goal progress: the Inbox to
//! zero, overdue and due-next-week actions, waiting items to follow up, active projects without
//! a next action, a skim of Someday, next week's calendar and, while the part `goals` is on,
//! the goals. Each entry carries proposals (complete, defer, drop, new next action) that change
//! nothing until the user accepts one. The model only rephrases the summary and the questions
//! in the tone from settings ([`crate::brief::phrase_with`]); any failure keeps the plain text.
//! Reviews are stored in `lh.db` with every proposal's outcome.

use std::sync::Arc;

use jiff::civil::Date;
use jiff::{Timestamp, ToSpan, ZonedDateTime};
use lh_core::i18n::{Lang, t};
use lh_core::tr;
use lh_proto::brief::BriefCalendar;
use lh_proto::goals::{GoalPatch, GoalSummary};
use lh_proto::review::{
    AcceptProposal, NewReview, Review, ReviewDelivery, ReviewEntry, ReviewList, ReviewOutcome,
    ReviewProposal, ReviewReady, ReviewStep,
};
use lh_proto::{InboxItem, MoveRequest, NewTask, Project, ProjectPatch, TaskItem, TaskPatch};
use tokio::sync::{Mutex, broadcast};

use crate::brief::{
    BriefChannel, day_text, hhmm, phrase_with, range_calendar, tone_name, tone_style,
};
use crate::calendar::Calendar;
use crate::goals::Goals;
use crate::lists::{self, When};
use crate::modules::ModuleRegistry;
use crate::settings::Channel;
use crate::store::{Store, StoreError};
use crate::tasks::Tasks;
use crate::temporal::TimeCtx;

pub const MODULE: &str = "productivity";
pub const PART: &str = "weekly_review";
/// Days ahead the actions, waiting and calendar steps look at.
pub const AHEAD_DAYS: i64 = 7;
/// Default shift of a `defer` proposal.
pub const DEFER_DAYS: i64 = 7;
/// An open review younger than this is continued instead of starting a new one.
pub const REUSE_DAYS: i64 = 3;
/// An open review older than this is stale: it is marked `abandoned` automatically, so neither
/// the app nor `lh review` offers to continue it with week-old facts (#26).
pub const STALE_DAYS: i64 = 7;
/// Most entries per step.
pub const STEP_MAX: usize = 30;
pub const LIST_DEFAULT: usize = 10;
pub const LIST_MAX: usize = 100;

#[derive(Debug, Clone, PartialEq)]
pub enum ReviewError {
    Invalid(String),
    NotFound(String),
    Conflict(String),
    ModuleDisabled,
    Internal(String),
}

impl ReviewError {
    pub fn code(&self) -> &'static str {
        match self {
            ReviewError::Invalid(_) => "invalid_request",
            ReviewError::NotFound(_) => "not_found",
            ReviewError::Conflict(_) => "conflict",
            ReviewError::ModuleDisabled => "module_disabled",
            ReviewError::Internal(_) => "internal",
        }
    }
}

impl std::fmt::Display for ReviewError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReviewError::Invalid(m)
            | ReviewError::NotFound(m)
            | ReviewError::Conflict(m)
            | ReviewError::Internal(m) => write!(f, "{m}"),
            ReviewError::ModuleDisabled => write!(
                f,
                "the weekly review is off: turn on the productivity module and its part weekly_review (lh module enable productivity; lh settings set modules.productivity.weekly_review true)"
            ),
        }
    }
}

impl From<StoreError> for ReviewError {
    fn from(e: StoreError) -> Self {
        ReviewError::Internal(e.to_string())
    }
}

impl From<crate::tasks::TasksError> for ReviewError {
    fn from(e: crate::tasks::TasksError) -> Self {
        use crate::tasks::TasksError as E;
        match e {
            E::Invalid(m) => ReviewError::Invalid(m),
            E::NotFound(m) => ReviewError::NotFound(m),
            E::Conflict(m) => ReviewError::Conflict(m),
            E::ModuleDisabled => ReviewError::ModuleDisabled,
            E::Internal(m) => ReviewError::Internal(m),
        }
    }
}

pub type Result<T, E = ReviewError> = std::result::Result<T, E>;

/// What code gathered for a review.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub inbox: Vec<InboxItem>,
    pub items: Vec<TaskItem>,
    pub projects: Vec<Project>,
    /// Events from tomorrow for [`AHEAD_DAYS`] days.
    pub calendar: BriefCalendar,
    /// Active goals; `None` while the part `goals` is off (no step).
    pub goals: Option<Vec<GoalSummary>>,
    /// Person entity id → name, for waiting items linked to a person (add-people-v0).
    pub person_names: std::collections::BTreeMap<String, String>,
}

struct Ids(u32);

impl Ids {
    fn next(&mut self) -> String {
        self.0 += 1;
        self.0.to_string()
    }
}

fn proposal(ids: &mut Ids, kind: &str, label: String) -> ReviewProposal {
    ReviewProposal {
        id: ids.next(),
        kind: kind.into(),
        label,
        date: None,
        needs_title: false,
        status: "pending".into(),
        result: None,
        error: None,
    }
}

fn defer_proposal(ids: &mut Ids, date: Date, lang: Lang) -> ReviewProposal {
    let mut p = proposal(
        ids,
        "defer",
        tr!(lang, "review.p.defer", date = day_text(date, lang)),
    );
    p.date = Some(date.to_string());
    p
}

fn next_action_proposal(ids: &mut Ids, lang: Lang) -> ReviewProposal {
    let mut p = proposal(ids, "next_action", t(lang, "review.p.next_action").into());
    p.needs_title = true;
    p
}

/// A due or follow-up date as text: `3 декабря` or `3 декабря 10:00`.
fn date_text(it: &TaskItem, now: &ZonedDateTime, lang: Lang) -> Option<String> {
    Some(match it.due.as_ref().and_then(lists::when)? {
        When::Day(d) => day_text(d, lang),
        When::At(ts) => {
            let (d, time) = hhmm(ts, now);
            format!("{} {time}", day_text(d, lang))
        }
    })
}

fn day_of(it: &TaskItem, now: &ZonedDateTime) -> Option<Date> {
    Some(match it.due.as_ref().and_then(lists::when)? {
        When::Day(d) => d,
        When::At(ts) => ts.to_zoned_datetime(now.time_zone().clone()).date(),
    })
}

fn step(id: &str, entries: Vec<ReviewEntry>, lang: Lang) -> ReviewStep {
    let question = if entries.is_empty() {
        t(lang, "review.q.nothing").to_string()
    } else {
        t(lang, &format!("review.q.{id}")).to_string()
    };
    ReviewStep {
        id: id.into(),
        title: t(lang, &format!("review.step.{id}")).into(),
        question,
        note: None,
        entries,
        done: false,
    }
}

fn sorted_by_due(mut v: Vec<TaskItem>, now: &ZonedDateTime) -> Vec<TaskItem> {
    v.sort_by_cached_key(|it| (day_of(it, now), it.created_at.clone(), it.id.clone()));
    v
}

/// The steps of a review at `as_of` (pure: tested with a fixed clock).
pub fn build(as_of: &ZonedDateTime, f: &Facts, lang: Lang) -> Vec<ReviewStep> {
    let today = as_of.date();
    let horizon = today.checked_add(AHEAD_DAYS.days()).unwrap_or(today);
    let defer_to = today.checked_add(DEFER_DAYS.days()).unwrap_or(today);
    let mut ids = Ids(0);
    let mut steps = Vec::new();

    // 1. Inbox to zero: what is there and how old the oldest is (clarify does the rest).
    let mut inbox: Vec<&InboxItem> = f.inbox.iter().collect();
    inbox.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    let mut s = step(
        "inbox",
        inbox
            .iter()
            .take(STEP_MAX)
            .map(|i| ReviewEntry {
                kind: "inbox".into(),
                id: i.id.clone(),
                title: i.text.lines().next().unwrap_or("").to_string(),
                detail: None,
                proposals: vec![],
            })
            .collect(),
        lang,
    );
    if let Some(oldest) = inbox.first() {
        let days = oldest
            .created_at
            .parse::<Timestamp>()
            .map(|c| {
                let d = c.to_zoned_datetime(as_of.time_zone().clone()).date();
                (today - d).get_days().max(0)
            })
            .unwrap_or(0);
        s.note = Some(tr!(lang, "review.note.inbox", n = inbox.len(), days = days));
    } else {
        s.question = t(lang, "review.q.inbox_empty").into();
    }
    steps.push(s);

    // 2. Next actions: overdue, then due up to a week ahead.
    let dated: Vec<TaskItem> = f
        .items
        .iter()
        .filter(|it| it.status == "next")
        .filter(|it| day_of(it, as_of).is_some_and(|d| d <= horizon))
        .cloned()
        .collect();
    let entries = sorted_by_due(dated, as_of)
        .into_iter()
        .take(STEP_MAX)
        .map(|it| {
            let overdue = lists::is_overdue(&it, as_of);
            let when = date_text(&it, as_of, lang).unwrap_or_default();
            let detail = if overdue {
                tr!(lang, "review.d.overdue", date = when)
            } else {
                tr!(lang, "review.d.due", date = when)
            };
            let proposals = vec![
                proposal(&mut ids, "complete", t(lang, "review.p.complete").into()),
                defer_proposal(&mut ids, defer_to, lang),
                proposal(&mut ids, "drop", t(lang, "review.p.drop").into()),
            ];
            ReviewEntry {
                kind: "item".into(),
                id: it.id.clone(),
                title: it.title.clone(),
                detail: Some(detail),
                proposals,
            }
        })
        .collect();
    steps.push(step("actions", entries, lang));

    // 3. Waiting: every waiting item, those due for a follow-up first.
    let waiting: Vec<TaskItem> = f
        .items
        .iter()
        .filter(|it| it.status == "waiting")
        .cloned()
        .collect();
    let entries = sorted_by_due(waiting, as_of)
        .into_iter()
        .take(STEP_MAX)
        .map(|it| {
            let mut d = Vec::new();
            let person = it
                .waiting_person_id
                .as_ref()
                .and_then(|p| f.person_names.get(p));
            if let Some(w) = person.or(it.waiting_on.as_ref()) {
                d.push(tr!(lang, "review.d.waiting_on", who = w));
            }
            if let Some(when) = date_text(&it, as_of, lang) {
                d.push(tr!(lang, "review.d.follow_up", date = when));
            }
            let follow_up = day_of(&it, as_of).unwrap_or(today).max(today);
            let next = follow_up
                .checked_add(DEFER_DAYS.days())
                .unwrap_or(follow_up);
            let proposals = vec![
                proposal(&mut ids, "complete", t(lang, "review.p.received").into()),
                defer_proposal(
                    &mut ids,
                    if follow_up > today { next } else { defer_to },
                    lang,
                ),
                proposal(&mut ids, "drop", t(lang, "review.p.drop").into()),
            ];
            ReviewEntry {
                kind: "item".into(),
                id: it.id.clone(),
                title: it.title.clone(),
                detail: (!d.is_empty()).then(|| d.join(", ")),
                proposals,
            }
        })
        .collect();
    steps.push(step("waiting", entries, lang));

    // 4. Active projects without a next action.
    let entries = f
        .projects
        .iter()
        .filter(|p| p.status == "active" && lists::is_stalled(p, &f.items))
        .take(STEP_MAX)
        .map(|p| ReviewEntry {
            kind: "project".into(),
            id: p.id.clone(),
            title: p.outcome.clone(),
            detail: Some(t(lang, "review.d.no_next").into()),
            proposals: vec![
                next_action_proposal(&mut ids, lang),
                proposal(
                    &mut ids,
                    "defer",
                    t(lang, "review.p.project_someday").into(),
                ),
                proposal(&mut ids, "drop", t(lang, "review.p.drop").into()),
            ],
        })
        .collect();
    steps.push(step("projects", entries, lang));

    // 5. Someday: items and projects, oldest first.
    let mut someday: Vec<ReviewEntry> = Vec::new();
    let mut items: Vec<&TaskItem> = f.items.iter().filter(|i| i.status == "someday").collect();
    items.sort_by(|a, b| a.created_at.cmp(&b.created_at));
    for it in items {
        someday.push(ReviewEntry {
            kind: "item".into(),
            id: it.id.clone(),
            title: it.title.clone(),
            detail: None,
            proposals: vec![
                proposal(&mut ids, "next_action", t(lang, "review.p.activate").into()),
                proposal(&mut ids, "drop", t(lang, "review.p.drop").into()),
            ],
        });
    }
    for p in f.projects.iter().filter(|p| p.status == "someday") {
        someday.push(ReviewEntry {
            kind: "project".into(),
            id: p.id.clone(),
            title: p.outcome.clone(),
            detail: None,
            proposals: vec![
                next_action_proposal(&mut ids, lang),
                proposal(&mut ids, "drop", t(lang, "review.p.drop").into()),
            ],
        });
    }
    someday.truncate(STEP_MAX);
    steps.push(step("someday", someday, lang));

    // 6. Next week's calendar (read only).
    let events: Vec<ReviewEntry> = f
        .calendar
        .events
        .iter()
        .filter(|e| e.status != "cancelled")
        .take(STEP_MAX)
        .map(|e| {
            let start = e.start.parse::<Timestamp>().ok().map(|s| hhmm(s, as_of));
            let detail = match (e.all_day, start) {
                (true, _) => e
                    .start
                    .get(..10)
                    .and_then(|d| d.parse::<Date>().ok())
                    .map(|d| day_text(d, lang)),
                (false, Some((d, time))) => Some(format!("{} {time}", day_text(d, lang))),
                (false, None) => None,
            };
            ReviewEntry {
                kind: "event".into(),
                id: e.uid.clone(),
                title: e.title.clone(),
                detail,
                proposals: vec![],
            }
        })
        .collect();
    let mut s = step("calendar", events, lang);
    if !f.calendar.connected {
        s.note = Some(t(lang, "review.note.calendar_off").into());
    } else if f.calendar.stale {
        s.note = Some(t(lang, "review.note.calendar_unread").into());
    }
    steps.push(s);

    // 7. Goals (part `goals` on): progress, behind, stalled, reflections due.
    if let Some(goals) = &f.goals {
        let entries = goals
            .iter()
            .take(STEP_MAX)
            .map(|g| {
                let p = &g.progress;
                let mut d = Vec::new();
                match (p.percent, p.expected_percent) {
                    (Some(pct), Some(plan)) if p.schedule == "behind" => {
                        d.push(tr!(lang, "review.d.progress_plan", pct = pct, plan = plan))
                    }
                    (Some(pct), _) => d.push(tr!(lang, "review.d.progress", pct = pct)),
                    _ => {}
                }
                if p.stalled {
                    d.push(tr!(
                        lang,
                        "review.d.stalled",
                        days = p.days_without_movement
                    ));
                }
                if p.reflection_due {
                    d.push(t(lang, "review.d.reflection").into());
                }
                if p.needs_next_action {
                    d.push(t(lang, "review.d.no_next").into());
                }
                let proposals = if p.needs_next_action {
                    vec![next_action_proposal(&mut ids, lang)]
                } else {
                    vec![]
                };
                ReviewEntry {
                    kind: "goal".into(),
                    id: g.goal.id.clone(),
                    title: g.goal.title.clone(),
                    detail: (!d.is_empty()).then(|| d.join(", ")),
                    proposals,
                }
            })
            .collect();
        steps.push(step("goals", entries, lang));
    }
    steps
}

/// Counts for the summary and the Telegram prompt.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub inbox: usize,
    pub overdue: usize,
    pub soon: usize,
    pub waiting: usize,
    pub waiting_due: usize,
    pub projects: usize,
    pub someday: usize,
    pub events: usize,
}

pub fn counts(as_of: &ZonedDateTime, f: &Facts) -> Counts {
    let today = as_of.date();
    let horizon = today.checked_add(AHEAD_DAYS.days()).unwrap_or(today);
    let next = |it: &&TaskItem| it.status == "next";
    Counts {
        inbox: f.inbox.len(),
        overdue: f
            .items
            .iter()
            .filter(next)
            .filter(|it| lists::is_overdue(it, as_of))
            .count(),
        soon: f
            .items
            .iter()
            .filter(next)
            .filter(|it| !lists::is_overdue(it, as_of))
            .filter(|it| day_of(it, as_of).is_some_and(|d| d <= horizon))
            .count(),
        waiting: f.items.iter().filter(|i| i.status == "waiting").count(),
        waiting_due: f
            .items
            .iter()
            .filter(|i| i.status == "waiting")
            .filter(|it| day_of(it, as_of).is_some_and(|d| d <= today))
            .count(),
        projects: f
            .projects
            .iter()
            .filter(|p| p.status == "active" && lists::is_stalled(p, &f.items))
            .count(),
        someday: f.items.iter().filter(|i| i.status == "someday").count()
            + f.projects.iter().filter(|p| p.status == "someday").count(),
        events: f
            .calendar
            .events
            .iter()
            .filter(|e| e.status != "cancelled")
            .count(),
    }
}

/// The plain summary and questions, written by code in the UI language.
pub fn render_intro(as_of: &ZonedDateTime, f: &Facts, steps: &[ReviewStep], lang: Lang) -> String {
    let c = counts(as_of, f);
    let mut out = vec![
        tr!(
            lang,
            "review.intro.head",
            date = day_text(as_of.date(), lang)
        ),
        tr!(lang, "review.intro.inbox", n = c.inbox),
        tr!(
            lang,
            "review.intro.actions",
            overdue = c.overdue,
            soon = c.soon
        ),
        tr!(
            lang,
            "review.intro.waiting",
            n = c.waiting,
            due = c.waiting_due
        ),
        tr!(lang, "review.intro.projects", n = c.projects),
        tr!(lang, "review.intro.someday", n = c.someday),
    ];
    if f.calendar.connected {
        out.push(tr!(lang, "review.intro.calendar", n = c.events));
    }
    if let Some(goals) = &f.goals {
        let p = |f: fn(&GoalSummary) -> bool| goals.iter().filter(|g| f(g)).count();
        out.push(tr!(
            lang,
            "review.intro.goals",
            n = goals.len(),
            behind = p(|g| g.progress.schedule == "behind"),
            stalled = p(|g| g.progress.stalled),
            due = p(|g| g.progress.reflection_due)
        ));
    }
    out.push(String::new());
    out.push(t(lang, "review.intro.questions").into());
    for s in steps.iter().filter(|s| !s.entries.is_empty()) {
        out.push(format!("• {}", s.question));
    }
    out.join("\n")
}

/// The Telegram prompt: short, no interaction there for now.
pub fn telegram_text(as_of: &ZonedDateTime, f: &Facts, lang: Lang) -> String {
    let c = counts(as_of, f);
    let summary = tr!(
        lang,
        "review.telegram.summary",
        inbox = c.inbox,
        overdue = c.overdue,
        waiting = c.waiting,
        projects = c.projects
    );
    tr!(lang, "review.telegram", summary = summary)
}

/// System prompt of the phrasing call.
pub fn system_prompt(tone: crate::settings::Tone, lang: Lang) -> String {
    format!(
        "You open the user's weekly review in Little Helper, a personal assistant. Rewrite the \
         summary and the questions you are given as a short message in {}. Tone — {}. Rules: \
         use only the given facts; keep every count and every question; do not add, drop or \
         change any date or number and do not compute anything; never shame, guilt or pressure \
         the user; plain text without Markdown headings or tables; at most 12 lines. Answer \
         with the message only.",
        match lang {
            Lang::Ru => "Russian",
            Lang::En => "English",
        },
        tone_style(tone)
    )
}

/// Weekly reviews: build, phrase, store, apply accepted proposals.
pub struct Reviews {
    store: Store,
    time: Arc<TimeCtx>,
    modules: Arc<ModuleRegistry>,
    tasks: Arc<Tasks>,
    calendar: Arc<Calendar>,
    goals: Arc<Goals>,
    telegram: Arc<dyn BriefChannel>,
    events: broadcast::Sender<ReviewReady>,
    write: Mutex<()>,
    people: std::sync::OnceLock<std::sync::Weak<crate::people::People>>,
}

/// The services a review reads and changes.
pub struct Parts {
    pub tasks: Arc<Tasks>,
    pub calendar: Arc<Calendar>,
    pub goals: Arc<Goals>,
    pub telegram: Arc<dyn BriefChannel>,
}

impl Reviews {
    /// People for waiting items linked to a person (add-people-v0).
    pub fn set_people(&self, p: &Arc<crate::people::People>) {
        let _ = self.people.set(Arc::downgrade(p));
    }

    pub fn new(
        store: Store,
        time: Arc<TimeCtx>,
        modules: Arc<ModuleRegistry>,
        p: Parts,
    ) -> Reviews {
        Reviews {
            store,
            time,
            modules,
            tasks: p.tasks,
            calendar: p.calendar,
            goals: p.goals,
            telegram: p.telegram,
            events: broadcast::channel(16).0,
            write: Mutex::new(()),
            people: std::sync::OnceLock::new(),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ReviewReady> {
        self.events.subscribe()
    }

    /// Module `productivity` and its part `weekly_review` are on.
    pub fn enabled(&self) -> bool {
        self.modules
            .active(&self.time.settings.current())
            .allows(MODULE, Some(PART))
    }

    fn gate(&self) -> Result<()> {
        if self.enabled() {
            Ok(())
        } else {
            Err(ReviewError::ModuleDisabled)
        }
    }

    fn stamp(&self) -> String {
        self.store.db().stamp()
    }

    /// The facts at now.
    pub async fn facts(&self) -> Result<(ZonedDateTime, Facts)> {
        let as_of = self.time.now();
        let today = as_of.date();
        let from = today.tomorrow().unwrap_or(today);
        let to = from.checked_add(AHEAD_DAYS.days()).unwrap_or(from);
        let calendar = range_calendar(&self.calendar, &self.time, from, to, false).await;
        let (inbox, items, projects) = self
            .store
            .call(|db| {
                Ok((
                    db.list_inbox(Some("inbox"))?,
                    db.list_tasks(None)?,
                    db.list_projects(None)?,
                ))
            })
            .await?;
        let person_names = match self.people.get().and_then(std::sync::Weak::upgrade) {
            Some(p) => p
                .directory()
                .await
                .map(|d| {
                    d.all()
                        .filter_map(|e| d.root(&e.id).map(|r| (e.id.clone(), r.name.clone())))
                        .collect()
                })
                .unwrap_or_default(),
            None => Default::default(),
        };
        let goals = if self.goals.enabled() {
            match self.goals.list("active").await {
                Ok(l) => Some(l.goals),
                Err(e) => {
                    tracing::warn!("review: goals unreadable: {e}");
                    Some(Vec::new())
                }
            }
        } else {
            None
        };
        Ok((
            as_of,
            Facts {
                inbox,
                items,
                projects,
                calendar,
                goals,
                person_names,
            },
        ))
    }

    async fn save(&self, r: &Review) -> Result<()> {
        let row = r.clone();
        self.store.call(move |db| db.put_review(&row)).await?;
        Ok(())
    }

    /// Whether `r` was created at least `days` ago.
    fn older_than(&self, r: &Review, days: i64) -> bool {
        let now = Timestamp::from_microsecond((self.time.clock)()).unwrap_or(Timestamp::UNIX_EPOCH);
        r.created_at
            .parse::<Timestamp>()
            .map(|c| now.as_second() - c.as_second() >= days * 86_400)
            .unwrap_or(false)
    }

    /// Mark open reviews older than [`STALE_DAYS`] `abandoned`.
    async fn expire_stale(&self) -> Result<()> {
        let open = self
            .store
            .call(|db| db.list_reviews(Some("open"), LIST_MAX))
            .await?;
        for mut r in open {
            if self.older_than(&r, STALE_DAYS) {
                tracing::info!(
                    "review: {} is older than {STALE_DAYS} days, abandoned",
                    r.id
                );
                r.status = "abandoned".into();
                r.updated_at = self.stamp();
                self.save(&r).await?;
            }
        }
        Ok(())
    }

    /// The newest open review, if any; stale ones are abandoned first.
    pub async fn current(&self) -> Result<Option<Review>> {
        self.expire_stale().await?;
        Ok(self
            .store
            .call(|db| db.list_reviews(Some("open"), 1))
            .await?
            .into_iter()
            .next())
    }

    /// `POST /v1/reviews`: continue the open review younger than [`REUSE_DAYS`], else (or
    /// with `fresh`) abandon it and start a new one. `(review, created)`.
    pub async fn start(&self, req: NewReview, trigger: &str) -> Result<(Review, bool)> {
        self.gate()?;
        let _w = self.write.lock().await;
        if let Some(mut open) = self.current().await? {
            let young = !self.older_than(&open, REUSE_DAYS);
            if young && !req.fresh {
                return Ok((open, false));
            }
            open.status = "abandoned".into();
            open.updated_at = self.stamp();
            self.save(&open).await?;
        }
        let (as_of, facts) = self.facts().await?;
        let settings = self.time.settings.current();
        let lang = settings.ui.language;
        let steps = build(&as_of, &facts, lang);
        let plain = render_intro(&as_of, &facts, &steps, lang);
        let tone = settings.nudges.tone;
        let (model, phrased) = phrase_with(&self.time, &system_prompt(tone, lang), &plain).await;
        let (source, intro, fallback) = match phrased {
            Ok(t) => ("model", t, None),
            Err(why) => {
                tracing::info!("review: plain text used: {why}");
                ("template", plain, Some(why))
            }
        };
        let now = self.stamp();
        let mut r = Review {
            id: uuid::Uuid::now_v7().to_string(),
            status: "open".into(),
            trigger: trigger.into(),
            created_at: now.clone(),
            updated_at: now,
            completed_at: None,
            as_of: as_of.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string(),
            tone: tone_name(tone).into(),
            intro,
            source: source.into(),
            model: if source == "model" { model } else { None },
            fallback,
            steps,
            outcome: ReviewOutcome::default(),
            deliveries: vec![ReviewDelivery {
                channel: "app".into(),
                status: "delivered".into(),
                error: None,
            }],
        };
        if trigger == "scheduled" && settings.nudges.channels.contains(&Channel::Telegram) {
            let text = telegram_text(&as_of, &facts, lang);
            let res = self.telegram.send_text(&text).await;
            if let Err(e) = &res {
                tracing::warn!("review: telegram delivery failed: {e}");
            }
            r.deliveries.push(ReviewDelivery {
                channel: "telegram".into(),
                status: if res.is_ok() { "delivered" } else { "failed" }.into(),
                error: res.err(),
            });
        }
        self.save(&r).await?;
        let _ = self.events.send(ReviewReady {
            id: r.id.clone(),
            trigger: r.trigger.clone(),
        });
        Ok((r, true))
    }

    /// The scheduled job: prepare (or continue) a review and announce it.
    pub async fn scheduled(&self) -> Result<Review> {
        self.start(NewReview::default(), "scheduled")
            .await
            .map(|(r, _)| r)
    }

    pub async fn get(&self, id: &str) -> Result<Review> {
        self.expire_stale().await?;
        let key = id.to_string();
        self.store
            .call(move |db| db.get_review(&key))
            .await?
            .ok_or_else(|| ReviewError::NotFound(format!("review {id} not found")))
    }

    /// `GET /v1/reviews?status=&limit=`.
    pub async fn list(&self, status: Option<&str>, limit: Option<usize>) -> Result<ReviewList> {
        if let Some(s) = status
            && !["open", "done", "abandoned"].contains(&s)
        {
            return Err(ReviewError::Invalid(format!(
                "unknown status `{s}`; expected open, done or abandoned"
            )));
        }
        self.expire_stale().await?;
        let status = status.map(str::to_string);
        let limit = limit.unwrap_or(LIST_DEFAULT).clamp(1, LIST_MAX);
        let reviews = self
            .store
            .call(move |db| db.list_reviews(status.as_deref(), limit))
            .await?;
        Ok(ReviewList { reviews })
    }

    async fn open(&self, id: &str) -> Result<Review> {
        let r = self.get(id).await?;
        if r.status != "open" {
            return Err(ReviewError::Conflict(format!(
                "review {id} is {}; start a new one with lh review",
                r.status
            )));
        }
        Ok(r)
    }

    fn locate(r: &Review, pid: &str) -> Result<(usize, usize, usize)> {
        for (si, s) in r.steps.iter().enumerate() {
            for (ei, e) in s.entries.iter().enumerate() {
                if let Some(pi) = e.proposals.iter().position(|p| p.id == pid) {
                    return Ok((si, ei, pi));
                }
            }
        }
        Err(ReviewError::NotFound(format!(
            "proposal {pid} not found in review {}",
            r.id
        )))
    }

    /// `POST /v1/reviews/{id}/proposals/{pid}/accept`: apply one proposal. Others of the same
    /// entry are skipped.
    pub async fn accept(&self, id: &str, pid: &str, req: AcceptProposal) -> Result<Review> {
        self.gate()?;
        let _w = self.write.lock().await;
        let mut r = self.open(id).await?;
        let (si, ei, pi) = Self::locate(&r, pid)?;
        let p = r.steps[si].entries[ei].proposals[pi].clone();
        if p.status != "pending" {
            return Err(ReviewError::Conflict(format!(
                "proposal {pid} is already {}",
                p.status
            )));
        }
        let step = r.steps[si].id.clone();
        let entry = r.steps[si].entries[ei].clone();
        if p.needs_title && req.title.as_deref().is_none_or(|t| t.trim().is_empty()) {
            return Err(ReviewError::Invalid(
                "this proposal needs `title`: the next action, verb first".into(),
            ));
        }
        let applied = self.apply(&step, &entry, &p, &req).await;
        let now = self.stamp();
        {
            let props = &mut r.steps[si].entries[ei].proposals;
            match &applied {
                Ok(result) => {
                    props[pi].status = "accepted".into();
                    props[pi].result = result.clone();
                    props[pi].error = None;
                    for (i, o) in props.iter_mut().enumerate() {
                        if i != pi && o.status == "pending" {
                            o.status = "skipped".into();
                        }
                    }
                }
                Err(e) => {
                    props[pi].status = "failed".into();
                    props[pi].error = Some(e.to_string());
                }
            }
        }
        r.outcome = outcome(&r);
        r.updated_at = now;
        self.save(&r).await?;
        applied.map(|_| r)
    }

    /// Carry out one proposal; `Some(id)` of what it created.
    async fn apply(
        &self,
        step: &str,
        e: &ReviewEntry,
        p: &ReviewProposal,
        req: &AcceptProposal,
    ) -> Result<Option<String>> {
        let title = req
            .title
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .to_string();
        let date = req
            .date
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty())
            .map(str::to_string)
            .or_else(|| p.date.clone());
        match (e.kind.as_str(), p.kind.as_str()) {
            ("item", "complete") => {
                self.tasks.complete(&e.id).await?;
                Ok(None)
            }
            ("item", "defer") => {
                let due = date.ok_or_else(|| ReviewError::Invalid("`date` is needed".into()))?;
                self.tasks
                    .patch(
                        &e.id,
                        TaskPatch {
                            due: Some(due),
                            ..TaskPatch::default()
                        },
                    )
                    .await?;
                Ok(None)
            }
            ("item", "drop") => {
                self.move_item(&e.id, "trashed").await?;
                Ok(None)
            }
            ("item", "next_action") if step == "someday" => {
                let it = self.move_item(&e.id, "next").await?;
                if !title.is_empty() && title != it.title {
                    self.tasks
                        .patch(
                            &e.id,
                            TaskPatch {
                                title: Some(title),
                                ..TaskPatch::default()
                            },
                        )
                        .await?;
                }
                Ok(None)
            }
            ("project", "next_action") => {
                let it = self
                    .tasks
                    .create(NewTask {
                        title,
                        project_id: Some(e.id.clone()),
                        ..NewTask::default()
                    })
                    .await?;
                let p = self.tasks.get_project(&e.id).await?;
                if p.status != "active" {
                    self.project_status(&e.id, "active").await?;
                }
                Ok(Some(it.id))
            }
            ("project", "defer") => {
                self.project_status(&e.id, "someday").await?;
                Ok(None)
            }
            ("project", "drop") => {
                self.project_status(&e.id, "dropped").await?;
                Ok(None)
            }
            ("goal", "next_action") => {
                let g = self
                    .goals
                    .get(&e.id)
                    .await
                    .map_err(|e| ReviewError::Invalid(e.to_string()))?;
                let it = self
                    .tasks
                    .create(NewTask {
                        title,
                        project_id: g.project_ids.first().cloned(),
                        ..NewTask::default()
                    })
                    .await?;
                self.goals
                    .patch(
                        &e.id,
                        GoalPatch {
                            next_action_id: Some(it.id.clone()),
                            ..GoalPatch::default()
                        },
                    )
                    .await
                    .map_err(|e| ReviewError::Invalid(e.to_string()))?;
                Ok(Some(it.id))
            }
            (k, p) => Err(ReviewError::Invalid(format!(
                "proposal {p} does not apply to a {k}"
            ))),
        }
    }

    async fn move_item(&self, id: &str, list: &str) -> Result<TaskItem> {
        Ok(self
            .tasks
            .move_to(
                id,
                MoveRequest {
                    list: list.into(),
                    waiting_on: None,
                },
            )
            .await?)
    }

    async fn project_status(&self, id: &str, status: &str) -> Result<()> {
        self.tasks
            .patch_project(
                id,
                ProjectPatch {
                    status: Some(status.into()),
                    ..ProjectPatch::default()
                },
            )
            .await?;
        Ok(())
    }

    /// `POST /v1/reviews/{id}/proposals/{pid}/skip`.
    pub async fn skip(&self, id: &str, pid: &str) -> Result<Review> {
        self.gate()?;
        let _w = self.write.lock().await;
        let mut r = self.open(id).await?;
        let (si, ei, pi) = Self::locate(&r, pid)?;
        let p = &mut r.steps[si].entries[ei].proposals[pi];
        if p.status != "pending" {
            return Err(ReviewError::Conflict(format!(
                "proposal {pid} is already {}",
                p.status
            )));
        }
        p.status = "skipped".into();
        r.outcome = outcome(&r);
        r.updated_at = self.stamp();
        self.save(&r).await?;
        Ok(r)
    }

    /// `POST /v1/reviews/{id}/steps/{step}/done`.
    pub async fn step_done(&self, id: &str, step: &str) -> Result<Review> {
        self.gate()?;
        let _w = self.write.lock().await;
        let mut r = self.open(id).await?;
        let s = r
            .steps
            .iter_mut()
            .find(|s| s.id == step)
            .ok_or_else(|| ReviewError::NotFound(format!("step {step} not in review {id}")))?;
        s.done = true;
        r.updated_at = self.stamp();
        self.save(&r).await?;
        Ok(r)
    }

    /// `POST /v1/reviews/{id}/complete`: the review is done; pending proposals are skipped.
    pub async fn complete(&self, id: &str) -> Result<Review> {
        self.gate()?;
        let _w = self.write.lock().await;
        let mut r = self.open(id).await?;
        for p in r
            .steps
            .iter_mut()
            .flat_map(|s| s.entries.iter_mut())
            .flat_map(|e| e.proposals.iter_mut())
        {
            if p.status == "pending" {
                p.status = "skipped".into();
            }
        }
        for s in &mut r.steps {
            s.done = true;
        }
        let now = self.stamp();
        r.status = "done".into();
        r.completed_at = Some(now.clone());
        r.updated_at = now;
        r.outcome = outcome(&r);
        self.save(&r).await?;
        Ok(r)
    }
}

/// Counts of proposal outcomes. An entry's skipped alternatives to an accepted proposal are
/// not counted as skipped.
pub fn outcome(r: &Review) -> ReviewOutcome {
    let mut o = ReviewOutcome::default();
    for e in r.steps.iter().flat_map(|s| &s.entries) {
        let accepted = e.proposals.iter().any(|p| p.status == "accepted");
        for p in &e.proposals {
            match p.status.as_str() {
                "accepted" => {
                    o.accepted += 1;
                    match p.kind.as_str() {
                        "complete" => o.completed += 1,
                        "defer" => o.deferred += 1,
                        "drop" => o.dropped += 1,
                        "next_action" => o.next_actions += 1,
                        _ => {}
                    }
                }
                "failed" => o.failed += 1,
                "skipped" if !accepted => o.skipped += 1,
                _ => {}
            }
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use lh_proto::SuggestedDate;
    use lh_proto::calendar::CalendarEvent;
    use lh_proto::goals::{Goal, GoalProgress};

    fn now() -> ZonedDateTime {
        // Sunday 18:00
        "2026-12-06T18:00:00+03:00[Europe/Moscow]".parse().unwrap()
    }

    fn item(id: &str, status: &str, due: Option<&str>) -> TaskItem {
        TaskItem {
            id: id.into(),
            title: format!("Дело {id}"),
            notes: None,
            status: status.into(),
            contexts: vec![],
            project_id: None,
            energy: None,
            estimate_min: None,
            due: due.map(|v| SuggestedDate {
                text: v.into(),
                value: Some(v.into()),
                ..SuggestedDate::default()
            }),
            defer_until: None,
            waiting_on: None,
            waiting_person_id: None,
            inbox_id: None,
            created_at: format!("2026-11-0{}T10:00:00.000000Z", id.len()),
            updated_at: "2026-11-01T10:00:00.000000Z".into(),
            completed_at: None,
            planned_start: None,
            blocked_by: Vec::new(),
        }
    }

    fn project(id: &str, status: &str) -> Project {
        Project {
            id: id.into(),
            outcome: format!("Проект {id}"),
            status: status.into(),
            created_at: "2026-11-01T10:00:00.000000Z".into(),
            updated_at: "2026-11-01T10:00:00.000000Z".into(),
            completed_at: None,
        }
    }

    fn ids(s: &ReviewStep) -> Vec<&str> {
        s.entries.iter().map(|e| e.id.as_str()).collect()
    }

    fn facts() -> Facts {
        let mut waiting = item("w1", "waiting", Some("2026-12-04"));
        waiting.waiting_on = Some("Олег".into());
        let mut in_project = item("p2a", "next", None);
        in_project.project_id = Some("p2".into());
        Facts {
            inbox: vec![],
            items: vec![
                item("late", "next", Some("2026-12-01")),
                item("soon", "next", Some("2026-12-10T10:00:00+03:00")),
                item("far", "next", Some("2026-12-20")),
                item("undated", "next", None),
                waiting,
                item("sd", "someday", None),
                item("done", "done", Some("2026-12-01")),
                in_project,
            ],
            projects: vec![
                project("p1", "active"),
                project("p2", "active"),
                project("p3", "someday"),
            ],
            calendar: BriefCalendar::default(),
            goals: None,
            person_names: Default::default(),
        }
    }

    #[test]
    fn steps_are_computed_by_code() {
        let steps = build(&now(), &facts(), Lang::Ru);
        let names: Vec<&str> = steps.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(
            names,
            [
                "inbox", "actions", "waiting", "projects", "someday", "calendar"
            ],
            "no goals step while the part is off"
        );
        assert_eq!(
            ids(&steps[1]),
            ["late", "soon"],
            "overdue, then due within 7 days"
        );
        assert_eq!(
            steps[1].entries[0].detail.as_deref(),
            Some("просрочено, срок 1 декабря")
        );
        assert_eq!(
            steps[1].entries[1].detail.as_deref(),
            Some("срок 10 декабря 10:00")
        );
        let kinds: Vec<&str> = steps[1].entries[0]
            .proposals
            .iter()
            .map(|p| p.kind.as_str())
            .collect();
        assert_eq!(kinds, ["complete", "defer", "drop"]);
        assert_eq!(
            steps[1].entries[0].proposals[1].date.as_deref(),
            Some("2026-12-13"),
            "defer: a week from today"
        );
        assert_eq!(ids(&steps[2]), ["w1"]);
        assert_eq!(
            steps[2].entries[0].detail.as_deref(),
            Some("ждём: Олег, контроль 4 декабря")
        );
        assert_eq!(ids(&steps[3]), ["p1"], "p2 has a next action");
        assert!(steps[3].entries[0].proposals[0].needs_title);
        assert_eq!(ids(&steps[4]), ["sd", "p3"]);
        assert!(steps[5].entries.is_empty());
        assert_eq!(steps[5].note.as_deref(), Some("Календарь не подключён."));
        assert_eq!(steps[0].question, "«Входящие» пусты.");
        // proposal ids are unique
        let mut all: Vec<&str> = steps
            .iter()
            .flat_map(|s| &s.entries)
            .flat_map(|e| &e.proposals)
            .map(|p| p.id.as_str())
            .collect();
        let n = all.len();
        all.dedup();
        assert_eq!(all.len(), n);
    }

    #[test]
    fn inbox_note_and_calendar_and_goals() {
        let mut f = facts();
        f.inbox = vec![InboxItem {
            id: "i1".into(),
            text: "позвонить маме\nвторая строка".into(),
            status: "inbox".into(),
            created_at: "2026-12-01T10:00:00.000000Z".into(),
            ..serde_json::from_value(serde_json::json!({
                "id": "x", "text": "", "status": "inbox", "source": {"channel": "cli"},
                "created_at": "", "updated_at": ""
            }))
            .unwrap()
        }];
        f.calendar = BriefCalendar {
            connected: true,
            stale: false,
            events: vec![CalendarEvent {
                title: "Стоматолог".into(),
                start: "2026-12-08T12:00:00Z".into(),
                end: "2026-12-08T13:00:00Z".into(),
                ..serde_json::from_value(serde_json::json!({
                    "calendar_id": "c", "account_id": "a", "calendar": "c", "uid": "e1",
                    "instance": "", "title": "", "start": "", "end": "", "all_day": false,
                    "status": "confirmed", "busy": true, "recurring": false
                }))
                .unwrap()
            }],
        };
        let goal: Goal = serde_json::from_value(serde_json::json!({
            "id": "g1", "title": "Полумарафон", "level": "year", "area": "personal",
            "framework": "woop", "status": "active", "start_date": "2026-11-01",
            "created_at": "", "updated_at": ""
        }))
        .unwrap();
        let progress: GoalProgress = serde_json::from_value(serde_json::json!({
            "percent": 20, "expected_percent": 40, "source": "key_results",
            "schedule": "behind", "stalled": true, "last_movement": "2026-11-27",
            "days_without_movement": 9, "needs_next_action": true, "actions_done": 0,
            "actions_total": 0, "review_rrule": "FREQ=WEEKLY;BYDAY=FR", "reflection_due": true
        }))
        .unwrap();
        f.goals = Some(vec![GoalSummary {
            goal,
            framework_title: "WOOP".into(),
            progress,
            key_results: vec![],
            next_action: None,
        }]);
        let steps = build(&now(), &f, Lang::Ru);
        assert_eq!(
            steps[0].note.as_deref(),
            Some("Во «Входящих» 1, самому старому 5 дн.")
        );
        assert_eq!(steps[0].entries[0].title, "позвонить маме");
        assert_eq!(
            steps[5].entries[0].detail.as_deref(),
            Some("8 декабря 15:00")
        );
        let g = &steps[6];
        assert_eq!(g.id, "goals");
        assert_eq!(
            g.entries[0].detail.as_deref(),
            Some("20% при плане 40%, без движения 9 дн., пора рефлексии, нет следующего действия")
        );
        assert_eq!(g.entries[0].proposals[0].kind, "next_action");
        let intro = render_intro(&now(), &f, &steps, Lang::Ru);
        assert!(intro.starts_with("Итоги недели, 6 декабря."), "{intro}");
        assert!(
            intro.contains("Активных целей: 1, отстают: 1, без движения: 1, пора рефлексии: 1."),
            "{intro}"
        );
        assert!(intro.contains("Событий на неделе: 1."), "{intro}");
        let tg = telegram_text(&now(), &f, Lang::Ru);
        assert!(tg.starts_with("Пора еженедельного обзора."), "{tg}");
        assert!(tg.contains("lh review"), "{tg}");
    }

    #[test]
    fn english_texts() {
        let steps = build(&now(), &facts(), Lang::En);
        assert_eq!(steps[1].title, "Actions: overdue and due this week");
        assert_eq!(
            steps[1].entries[0].detail.as_deref(),
            Some("overdue, due December 1")
        );
    }

    #[test]
    fn outcome_counts() {
        let mut steps = build(&now(), &facts(), Lang::Ru);
        steps[1].entries[0].proposals[0].status = "accepted".into();
        steps[1].entries[0].proposals[1].status = "skipped".into();
        steps[1].entries[1].proposals[2].status = "skipped".into();
        steps[3].entries[0].proposals[0].status = "failed".into();
        let r = Review {
            id: "r".into(),
            status: "open".into(),
            trigger: "manual".into(),
            created_at: String::new(),
            updated_at: String::new(),
            completed_at: None,
            as_of: String::new(),
            tone: "neutral".into(),
            intro: String::new(),
            source: "template".into(),
            model: None,
            fallback: None,
            steps,
            outcome: ReviewOutcome::default(),
            deliveries: vec![],
        };
        let o = outcome(&r);
        assert_eq!((o.accepted, o.completed, o.skipped, o.failed), (1, 1, 1, 1));
    }
}
