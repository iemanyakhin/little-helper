//! The daily brief (spec: daily-brief; add-daily-brief design §5–§8; concept §5.13 step 4).
//!
//! Code gathers the facts (the day's calendar from the cache, overdue and due actions,
//! waiting items to follow up, 3–5 suggested next actions in the "what now" order, stalled
//! projects, the Inbox count) and writes a plain text from them. The model only rewrites that
//! text in the tone from settings; an answer that brings a number the facts do not have, an
//! empty answer, no model or no connection gives the plain text instead. Briefs are stored in
//! `lh.db`, announced over SSE (`brief_ready`) and sent to Telegram when that channel is on
//! ([`crate::telegram::TelegramChannel`]).

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use jiff::civil::Date;
use jiff::{Timestamp, ZonedDateTime};
use lh_calendar::{Range, day_start};
use lh_core::i18n::{Lang, t};
use lh_core::tr;
use lh_models::{ChatRequest, Message, Reasoning};
use lh_proto::brief::{Brief, BriefCalendar, BriefData, BriefDelivery, BriefList, BriefReady};
use lh_proto::calendar::CalendarEvent;
use lh_proto::{NowFilters, Project, TaskItem};
use lh_time::cal::{EN_MON, EN_WD, RU_MON_GEN, WD_CODES, wd_index};
use tokio::sync::broadcast;

use crate::calendar::Calendar;
use crate::inbox::Inbox;
use crate::lists::{self, When};
use crate::scheduler;
use crate::settings::{Channel, Tone};
use crate::store::{Store, StoreError};
use crate::temporal::{TimeCtx, collect};

/// Longest wait for the model to phrase a brief.
pub const MODEL_TIMEOUT: Duration = Duration::from_secs(60);
/// Most suggested actions.
pub const SUGGESTED: usize = 5;
/// Most lines per section in the plain text.
pub const SECTION_LINES: usize = 10;
/// Briefs returned by `GET /v1/briefs` by default and at most.
pub const LIST_DEFAULT: usize = 20;
pub const LIST_MAX: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub enum BriefError {
    Invalid(String),
    NotFound(String),
    ModuleDisabled,
    Internal(String),
}

impl BriefError {
    pub fn code(&self) -> &'static str {
        match self {
            BriefError::Invalid(_) => "invalid_request",
            BriefError::NotFound(_) => "not_found",
            BriefError::ModuleDisabled => "module_disabled",
            BriefError::Internal(_) => "internal",
        }
    }
}

impl std::fmt::Display for BriefError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BriefError::Invalid(m) | BriefError::NotFound(m) | BriefError::Internal(m) => {
                write!(f, "{m}")
            }
            BriefError::ModuleDisabled => write!(
                f,
                "the productivity module is off; turn it on to get the morning brief (lh module enable productivity)"
            ),
        }
    }
}

impl From<StoreError> for BriefError {
    fn from(e: StoreError) -> Self {
        BriefError::Internal(e.to_string())
    }
}

pub type Result<T, E = BriefError> = std::result::Result<T, E>;

/// A channel a brief is sent to besides the app.
pub trait BriefChannel: Send + Sync {
    fn send<'a>(&'a self, brief: &'a Brief) -> BoxFuture<'a, Result<(), String>>;

    /// Send a short text (the weekly review prompt, a reminder). Channels that only carry
    /// briefs refuse it.
    fn send_text<'a>(&'a self, _text: &'a str) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async { Err("this channel only carries briefs".to_string()) })
    }
}

/// What code gathered for a brief.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    pub items: Vec<TaskItem>,
    pub projects: Vec<Project>,
    pub inbox: u32,
    pub calendar: BriefCalendar,
    /// Goals behind schedule, stalled or due for a reflection (add-goals; part `goals` on).
    pub goals: Vec<lh_proto::goals::BriefGoal>,
}

fn due_key(it: &TaskItem) -> (String, String, String) {
    (
        it.due
            .as_ref()
            .and_then(|d| d.value.clone())
            .unwrap_or_default(),
        it.created_at.clone(),
        it.id.clone(),
    )
}

/// The facts of a brief for `as_of` (pure: tested with a fixed clock).
pub fn build(as_of: &ZonedDateTime, f: Facts, quiet_day: bool) -> BriefData {
    let dated = |it: &TaskItem| it.due.as_ref().and_then(lists::when).is_some();
    let mut overdue: Vec<TaskItem> = f
        .items
        .iter()
        .filter(|it| {
            it.status == "next" && dated(it) && lists::urgency(it.due.as_ref(), as_of) == 0
        })
        .cloned()
        .collect();
    let mut due_today: Vec<TaskItem> = f
        .items
        .iter()
        .filter(|it| it.status == "next" && lists::urgency(it.due.as_ref(), as_of) == 1)
        .cloned()
        .collect();
    let mut waiting_due: Vec<TaskItem> = f
        .items
        .iter()
        .filter(|it| {
            it.status == "waiting" && dated(it) && lists::urgency(it.due.as_ref(), as_of) <= 1
        })
        .cloned()
        .collect();
    for v in [&mut overdue, &mut due_today, &mut waiting_due] {
        v.sort_by_cached_key(due_key);
    }
    let listed: BTreeSet<&str> = overdue
        .iter()
        .chain(&due_today)
        .map(|it| it.id.as_str())
        .collect();
    let ranked = lists::rank(
        &f.items,
        &f.projects,
        NowFilters {
            limit: lists::NOW_MAX,
            ..NowFilters::default()
        },
        as_of,
    );
    let suggested = ranked
        .actions
        .into_iter()
        .filter(|a| !listed.contains(a.item.id.as_str()))
        .take(SUGGESTED)
        .collect();
    let mut calendar = f.calendar;
    calendar.events.retain(|e| e.status != "cancelled");
    let date = as_of.date();
    BriefData {
        date: date.to_string(),
        zone: as_of.time_zone().iana_name().unwrap_or("UTC").to_string(),
        as_of: as_of.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string(),
        weekday: WD_CODES[wd_index(date)].to_string(),
        quiet_day,
        calendar,
        overdue,
        due_today,
        waiting_due,
        suggested,
        stalled_projects: ranked.stalled_projects,
        inbox: f.inbox,
        goals: f.goals,
        reminders: Vec::new(),
        waiting_people: Vec::new(),
    }
}

/// Weekdays after «на» (accusative).
const RU_WD_ACC: [&str; 7] = [
    "понедельник",
    "вторник",
    "среду",
    "четверг",
    "пятницу",
    "субботу",
    "воскресенье",
];

/// `1 декабря`.
pub fn ru_day(d: Date) -> String {
    format!("{} {}", d.day(), RU_MON_GEN[d.month() as usize - 1])
}

/// Local day and `HH:MM` of an instant in the zone of `now`.
pub fn hhmm(t: Timestamp, now: &ZonedDateTime) -> (Date, String) {
    let z = t.to_zoned_datetime(now.time_zone().clone());
    (z.date(), z.strftime("%H:%M").to_string())
}

/// `1 декабря` / `December 1`.
pub fn day_text(d: Date, lang: Lang) -> String {
    match lang {
        Lang::Ru => ru_day(d),
        Lang::En => format!("{} {}", EN_MON[d.month() as usize - 1], d.day()),
    }
}

/// A due or follow-up date as said in the brief; `(text, today with a time)`.
fn due_text(it: &TaskItem, now: &ZonedDateTime, lang: Lang) -> Option<(String, bool)> {
    let w = it.due.as_ref().and_then(lists::when)?;
    Some(match w {
        When::Day(d) => (day_text(d, lang), false),
        When::At(ts) => {
            let (d, time) = hhmm(ts, now);
            if d == now.date() {
                (tr!(lang, "brief.until", time = time), true)
            } else {
                (format!("{} {time}", day_text(d, lang)), false)
            }
        }
    })
}

fn event_line(e: &CalendarEvent, now: &ZonedDateTime, lang: Lang) -> String {
    let place = e
        .location
        .as_deref()
        .filter(|l| !l.trim().is_empty())
        .map(|l| format!(" ({l})"))
        .unwrap_or_default();
    if e.all_day {
        return tr!(lang, "brief.all_day", title = e.title, place = place);
    }
    let side =
        |s: &str| -> Option<(Date, String)> { s.parse::<Timestamp>().ok().map(|t| hhmm(t, now)) };
    let day = now.date();
    let from = match side(&e.start) {
        Some((d, t)) if d == day => t,
        _ => "…".to_string(),
    };
    let to = match side(&e.end) {
        Some((d, t)) if d == day => t,
        _ => "…".to_string(),
    };
    format!("• {from}–{to} {}{place}", e.title)
}

fn action_extra(it: &TaskItem, lang: Lang) -> String {
    let mut x: Vec<String> = it.contexts.clone();
    if let Some(m) = it.estimate_min {
        x.push(tr!(lang, "value.minutes", n = m));
    }
    if x.is_empty() {
        String::new()
    } else {
        format!(" ({})", x.join(", "))
    }
}

fn section(out: &mut Vec<String>, title: &str, lines: Vec<String>, lang: Lang) {
    if lines.is_empty() {
        return;
    }
    out.push(String::new());
    out.push(title.to_string());
    let n = lines.len();
    out.extend(lines.into_iter().take(SECTION_LINES));
    if n > SECTION_LINES {
        out.push(tr!(lang, "telegram.more", n = n - SECTION_LINES));
    }
}

/// The plain text of a brief, written by code in the UI language (`ui.language`).
pub fn render(d: &BriefData, lang: Lang) -> String {
    let now: ZonedDateTime = d
        .as_of
        .parse::<Timestamp>()
        .ok()
        .zip(jiff::tz::TimeZone::get(&d.zone).ok())
        .map(|(t, z)| t.to_zoned_datetime(z))
        .unwrap_or_else(ZonedDateTime::now);
    let date: Date = d.date.parse().unwrap_or(now.date());
    let weekday = match lang {
        Lang::Ru => RU_WD_ACC[wd_index(date)],
        Lang::En => EN_WD[wd_index(date)],
    };
    let mut out = vec![tr!(
        lang,
        "brief.head",
        weekday = weekday,
        date = day_text(date, lang)
    )];
    let mut cal: Vec<String> = d
        .calendar
        .events
        .iter()
        .map(|e| event_line(e, &now, lang))
        .collect();
    if !d.calendar.connected {
        cal.push(t(lang, "brief.calendar_off").into());
    } else if d.calendar.stale && cal.is_empty() {
        // a failed read is not an empty day
        cal.push(t(lang, "brief.calendar_unread").into());
    } else if cal.is_empty() {
        cal.push(t(lang, "brief.no_events").into());
    } else if d.calendar.stale {
        cal.push(t(lang, "brief.calendar_partial").into());
    }
    section(&mut out, t(lang, "brief.calendar"), cal, lang);
    section(
        &mut out,
        t(lang, "brief.overdue"),
        d.overdue
            .iter()
            .map(|it| match due_text(it, &now, lang) {
                Some((w, _)) => tr!(lang, "brief.overdue_line", title = it.title, when = w),
                None => format!("• {}", it.title),
            })
            .collect(),
        lang,
    );
    section(
        &mut out,
        t(lang, "brief.due_today"),
        d.due_today
            .iter()
            .map(|it| match due_text(it, &now, lang).filter(|(_, at)| *at) {
                Some((w, _)) => format!("• {} — {w}", it.title),
                None => format!("• {}", it.title),
            })
            .collect(),
        lang,
    );
    section(
        &mut out,
        t(lang, "brief.waiting"),
        d.waiting_due
            .iter()
            .map(|it| {
                let who = it
                    .waiting_on
                    .as_deref()
                    .map(|w| format!("{w}: "))
                    .unwrap_or_default();
                let when = due_text(it, &now, lang)
                    .map(|(w, _)| tr!(lang, "brief.follow_up", when = w))
                    .unwrap_or_default();
                format!("• {who}{}{when}", it.title)
            })
            .collect(),
        lang,
    );
    section(
        &mut out,
        t(lang, "brief.suggested"),
        d.suggested
            .iter()
            .enumerate()
            .map(|(i, a)| format!("{}. {}{}", i + 1, a.item.title, action_extra(&a.item, lang)))
            .collect(),
        lang,
    );
    section(
        &mut out,
        t(lang, "brief.stalled_projects"),
        d.stalled_projects
            .iter()
            .map(|p| format!("• {}", p.outcome))
            .collect(),
        lang,
    );
    section(
        &mut out,
        t(lang, "brief.reminders"),
        d.reminders
            .iter()
            .map(|r| match r.due.parse::<Timestamp>() {
                Ok(due) => format!(
                    "• {} — {}",
                    r.text,
                    crate::reminders::when_text(due, &now, lang)
                ),
                Err(_) => format!("• {}", r.text),
            })
            .collect(),
        lang,
    );
    section(
        &mut out,
        t(lang, "brief.waiting_people"),
        d.waiting_people
            .iter()
            .map(|p| tr!(lang, "brief.waiting_person", name = p.name, n = p.open))
            .collect(),
        lang,
    );
    if let Some(line) = crate::goals::brief_line(&d.goals, lang) {
        out.push(String::new());
        out.push(line);
    }
    let mut tail = Vec::new();
    if d.overdue.is_empty() && d.due_today.is_empty() && d.suggested.is_empty() {
        tail.push(t(lang, "brief.nothing_due").to_string());
    }
    if d.inbox > 0 {
        tail.push(tr!(lang, "brief.inbox", n = d.inbox));
    }
    if d.quiet_day {
        tail.push(t(lang, "brief.quiet_day").into());
    }
    if !tail.is_empty() {
        out.push(String::new());
        out.extend(tail);
    }
    out.join("\n")
}

/// The style fragment of a tone (concept §5.15).
pub fn tone_style(t: Tone) -> &'static str {
    match t {
        Tone::Neutral => {
            "neutral: state the facts plainly, then ask one short question about what to start with"
        }
        Tone::Supportive => {
            "supportive: warm and gentle, acknowledge what is already moving, no pressure"
        }
        Tone::Business => "business: brief and to the point, numbers first, no pleasantries",
        Tone::Coach => {
            "coach: mostly questions that help the user choose for themselves, no advice"
        }
    }
}

pub fn tone_name(t: Tone) -> &'static str {
    match t {
        Tone::Neutral => "neutral",
        Tone::Supportive => "supportive",
        Tone::Business => "business",
        Tone::Coach => "coach",
    }
}

/// System prompt of the phrasing call.
pub fn system_prompt(t: Tone, lang: Lang) -> String {
    format!(
        "You write the user's morning brief for Little Helper, a personal assistant. Rewrite the \
         facts you are given as a short message in {}. Tone — {}. Rules: use only the given \
         facts; keep every event, action, project and name; do not add, drop or change any date, \
         time or number and do not compute dates; never shame, guilt or pressure the user; plain \
         text without Markdown headings or tables; at most 20 lines. Answer with the message only.",
        match lang {
            Lang::Ru => "Russian",
            Lang::En => "English",
        },
        tone_style(t)
    )
}

fn numbers(s: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_ascii_digit() {
            cur.push(c);
        } else if !cur.is_empty() {
            out.insert(std::mem::take(&mut cur).trim_start_matches('0').to_string());
        }
    }
    if !cur.is_empty() {
        out.insert(cur.trim_start_matches('0').to_string());
    }
    out
}

/// Post-check of the model's text: not empty, and every number in it (dates, times, counts)
/// is one the facts have.
pub fn check(answer: &str, facts: &str) -> Result<String, String> {
    let text = answer.trim();
    if text.is_empty() {
        return Err("the model answered with an empty text".into());
    }
    let known = numbers(facts);
    let extra: Vec<String> = numbers(text)
        .into_iter()
        .filter(|n| !known.contains(n))
        .collect();
    if !extra.is_empty() {
        return Err(format!(
            "the model's text has numbers that are not in the facts: {}",
            extra.join(", ")
        ));
    }
    Ok(text.to_string())
}

/// Events from the start of `from` to the start of `to` (the calendar cache, or the sources when
/// `fresh`; a source that fails gives the cached events and `stale`; not connected gives an
/// empty, unconnected view).
pub async fn range_calendar(
    calendar: &Calendar,
    time: &TimeCtx,
    from: Date,
    to: Date,
    fresh: bool,
) -> BriefCalendar {
    let zone = time.zone();
    match calendar.connected().await {
        Ok(false) => return BriefCalendar::default(),
        Ok(true) => {}
        Err(e) => {
            tracing::warn!("calendar accounts unreadable: {e}");
            return BriefCalendar {
                connected: true,
                stale: true,
                events: vec![],
            };
        }
    }
    let range = Range::new(day_start(from, &zone), day_start(to, &zone));
    let got = match calendar.events(&range, &[], fresh).await {
        Ok(g) => calendar.events_view(&range, g).await,
        Err(e) => Err(e),
    };
    match got {
        Ok(v) => BriefCalendar {
            connected: true,
            stale: v.stale,
            events: v.events,
        },
        Err(e) => {
            tracing::warn!("calendar unreadable: {e}");
            BriefCalendar {
                connected: true,
                stale: true,
                events: vec![],
            }
        }
    }
}

/// Rewrite `facts` with the brief model (`modules.productivity.brief_model`, else
/// `default_model`) under `system`; the answer passes [`check`] or the reason is returned.
/// Used by the brief, the weekly review and goal reminders: the model only phrases.
pub async fn phrase_with(
    time: &TimeCtx,
    system: &str,
    facts: &str,
) -> (Option<String>, Result<String, String>) {
    let s = &time.settings;
    let Some(model) = s
        .current()
        .modules
        .productivity
        .brief_model
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .or_else(|| s.default_model())
    else {
        return (None, Err("no model is set (default_model)".into()));
    };
    let req = ChatRequest {
        model: model.clone(),
        system: Some(system.to_string()),
        messages: vec![Message::user(&format!(
            "Facts (the plain version):\n<<<\n{facts}\n>>>"
        ))],
        reasoning: Some(Reasoning::Off),
        ..ChatRequest::default()
    };
    let r = match tokio::time::timeout(MODEL_TIMEOUT, collect(time.models.stream(req))).await {
        Err(_) => Err(format!("no answer from {model} within {MODEL_TIMEOUT:?}")),
        Ok(Err(e)) => Err(format!("{model}: {e}")),
        Ok(Ok(text)) => check(&text, facts),
    };
    (Some(model), r)
}

/// Briefs: build, phrase, store, deliver, read.
pub struct Briefs {
    store: Store,
    time: Arc<TimeCtx>,
    inbox: Arc<Inbox>,
    calendar: Arc<Calendar>,
    telegram: Arc<dyn BriefChannel>,
    events: broadcast::Sender<BriefReady>,
    /// Goals for the brief line (add-goals), set once the service exists.
    goals: std::sync::OnceLock<std::sync::Weak<crate::goals::Goals>>,
    /// Reminders held back into the brief (add-reminders).
    reminders: std::sync::OnceLock<std::sync::Weak<crate::reminders::Reminders>>,
    /// People with open waiting items (add-people-v0).
    people: std::sync::OnceLock<std::sync::Weak<crate::people::People>>,
}

impl Briefs {
    pub fn new(
        store: Store,
        time: Arc<TimeCtx>,
        inbox: Arc<Inbox>,
        calendar: Arc<Calendar>,
        telegram: Arc<dyn BriefChannel>,
    ) -> Briefs {
        Briefs {
            store,
            time,
            inbox,
            calendar,
            telegram,
            events: broadcast::channel(16).0,
            goals: std::sync::OnceLock::new(),
            reminders: std::sync::OnceLock::new(),
            people: std::sync::OnceLock::new(),
        }
    }

    /// Reminders folded into the brief (add-reminders).
    pub fn set_people(&self, p: &Arc<crate::people::People>) {
        let _ = self.people.set(Arc::downgrade(p));
    }

    pub fn set_reminders(&self, r: &Arc<crate::reminders::Reminders>) {
        let _ = self.reminders.set(Arc::downgrade(r));
    }

    /// Goals for the brief line (add-goals).
    pub fn set_goals(&self, g: &Arc<crate::goals::Goals>) {
        let _ = self.goals.set(Arc::downgrade(g));
    }

    pub fn subscribe(&self) -> broadcast::Receiver<BriefReady> {
        self.events.subscribe()
    }

    /// `YYYY-MM-DD`.
    pub fn parse_date(s: &str) -> Result<Date> {
        let s = s.trim();
        if s.len() != 10 {
            return Err(BriefError::Invalid(format!(
                "bad date `{s}`, expected YYYY-MM-DD"
            )));
        }
        s.parse::<Date>()
            .map_err(|e| BriefError::Invalid(format!("bad date `{s}`: {e}")))
    }

    /// The moment the facts of `date` are computed for: now for today, else the brief time
    /// of that day.
    fn as_of(&self, date: Option<Date>) -> ZonedDateTime {
        let now = self.time.now();
        match date {
            Some(d) if d != now.date() => {
                let zone = self.time.zone();
                let t = scheduler::brief_time(&self.time.settings.current());
                scheduler::at(d, t, &zone).to_zoned_datetime(zone)
            }
            _ => now,
        }
    }

    async fn day_calendar(&self, date: Date, fresh: bool) -> BriefCalendar {
        range_calendar(
            &self.calendar,
            &self.time,
            date,
            date.tomorrow().unwrap_or(date),
            fresh,
        )
        .await
    }

    /// The facts for `date` (default today) without storing anything.
    pub async fn data(&self, date: Option<Date>) -> Result<BriefData> {
        self.data_with(date, false).await
    }

    /// [`Briefs::data`]; `fresh` reads the calendar from the sources, not the cache
    /// (daily-brief, "Fresh calendar for scheduled briefs").
    async fn data_with(&self, date: Option<Date>, fresh: bool) -> Result<BriefData> {
        let as_of = self.as_of(date);
        let calendar = self.day_calendar(as_of.date(), fresh).await;
        let (items, projects, inbox) = self
            .store
            .call(|db| {
                Ok((
                    db.list_tasks(None)?,
                    db.list_projects(None)?,
                    db.list_inbox(Some("inbox"))?.len() as u32,
                ))
            })
            .await?;
        let quiet = scheduler::is_quiet_day(as_of.date(), &self.time.settings.current().nudges);
        let goals = match self.goals.get().and_then(std::sync::Weak::upgrade) {
            Some(g) => g.brief_goals().await.unwrap_or_else(|e| {
                tracing::warn!("brief: goals unreadable: {e}");
                Vec::new()
            }),
            None => Vec::new(),
        };
        // held-back reminders belong to the next brief: today's
        let reminders = match self.reminders.get().and_then(std::sync::Weak::upgrade) {
            Some(r) if as_of.date() == self.time.now().date() => {
                r.folded().await.unwrap_or_else(|e| {
                    tracing::warn!("brief: reminders unreadable: {e}");
                    Vec::new()
                })
            }
            _ => Vec::new(),
        };
        let mut d = build(
            &as_of,
            Facts {
                items,
                projects,
                inbox,
                calendar,
                goals,
            },
            quiet,
        );
        d.reminders = reminders;
        if let Some(p) = self.people.get().and_then(std::sync::Weak::upgrade) {
            d.waiting_people = p
                .waiting_people()
                .await
                .into_iter()
                .map(|(name, open)| lh_proto::brief::WaitingPerson { name, open })
                .collect();
        }
        Ok(d)
    }

    /// The model's phrasing of the plain text, or why there is none.
    async fn phrase(
        &self,
        tone: Tone,
        lang: Lang,
        facts: &str,
    ) -> (Option<String>, Result<String, String>) {
        phrase_with(&self.time, &system_prompt(tone, lang), facts).await
    }

    /// Build, phrase, store and deliver a brief for `date` (default today).
    pub async fn generate(&self, date: Option<Date>, trigger: &str) -> Result<Brief> {
        self.build(date, trigger, true).await
    }

    /// [`Briefs::generate`]; `deliver: false` skips the Telegram channel (the caller answers
    /// with the text itself, e.g. `/brief` in Telegram).
    pub async fn build(&self, date: Option<Date>, trigger: &str, deliver: bool) -> Result<Brief> {
        if !self.inbox.module_enabled() {
            return Err(BriefError::ModuleDisabled);
        }
        // the scheduled and the Telegram brief read the calendar fresh
        let fresh = matches!(trigger, "scheduled" | "telegram");
        let data = self.data_with(date, fresh).await?;
        let settings = self.time.settings.current();
        let plain = render(&data, settings.ui.language);
        let tone = settings.nudges.tone;
        let (model, phrased) = self.phrase(tone, settings.ui.language, &plain).await;
        let (source, text, fallback) = match phrased {
            Ok(t) => ("model", t, None),
            Err(why) => {
                tracing::info!("brief: plain text used: {why}");
                ("template", plain, Some(why))
            }
        };
        let mut brief = Brief {
            id: uuid::Uuid::now_v7().to_string(),
            date: data.date.clone(),
            trigger: trigger.to_string(),
            created_at: self.store.db().stamp(),
            tone: tone_name(tone).to_string(),
            source: source.to_string(),
            model: if source == "model" { model } else { None },
            fallback,
            text,
            data,
            deliveries: vec![BriefDelivery {
                channel: "app".into(),
                status: "delivered".into(),
                error: None,
            }],
        };
        if deliver && settings.nudges.channels.contains(&Channel::Telegram) {
            let r = self.telegram.send(&brief).await;
            if let Err(e) = &r {
                tracing::warn!("brief: telegram delivery failed: {e}");
            }
            brief.deliveries.push(BriefDelivery {
                channel: "telegram".into(),
                status: if r.is_ok() { "delivered" } else { "failed" }.into(),
                error: r.err(),
            });
        }
        let row = brief.clone();
        self.store.call(move |db| db.insert_brief(&row)).await?;
        if !brief.data.reminders.is_empty()
            && let Some(r) = self.reminders.get().and_then(std::sync::Weak::upgrade)
        {
            let ids: Vec<String> = brief.data.reminders.iter().map(|r| r.id.clone()).collect();
            if let Err(e) = r.mark_briefed(&ids).await {
                tracing::warn!("brief: cannot mark reminders as shown: {e}");
            }
        }
        let _ = self.events.send(BriefReady {
            id: brief.id.clone(),
            date: brief.date.clone(),
            trigger: brief.trigger.clone(),
        });
        Ok(brief)
    }

    /// `GET /v1/briefs`: newest first, optionally of one date.
    pub async fn list(&self, date: Option<&str>, limit: Option<usize>) -> Result<BriefList> {
        let date = match date {
            Some(d) => Some(Self::parse_date(d)?.to_string()),
            None => None,
        };
        let limit = limit.unwrap_or(LIST_DEFAULT).clamp(1, LIST_MAX);
        let briefs = self
            .store
            .call(move |db| db.list_briefs(date.as_deref(), limit))
            .await?;
        Ok(BriefList { briefs })
    }

    /// The newest brief of today, if any.
    pub async fn today(&self) -> Result<Brief> {
        let today = self.time.now().date().to_string();
        self.list(Some(&today), Some(1))
            .await?
            .briefs
            .into_iter()
            .next()
            .ok_or_else(|| BriefError::NotFound(format!("no brief for {today} yet")))
    }

    pub async fn get(&self, id: &str) -> Result<Brief> {
        let key = id.to_string();
        self.store
            .call(move |db| db.get_brief(&key))
            .await?
            .ok_or_else(|| BriefError::NotFound(format!("brief {id} not found")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lh_proto::SuggestedDate;

    fn now() -> ZonedDateTime {
        "2026-12-01T09:00:00+03:00[Europe/Moscow]".parse().unwrap()
    }

    fn due(v: &str) -> Option<SuggestedDate> {
        Some(SuggestedDate {
            text: v.into(),
            value: Some(v.into()),
            ..SuggestedDate::default()
        })
    }

    fn item(id: &str, status: &str, due_v: Option<&str>) -> TaskItem {
        TaskItem {
            id: id.into(),
            title: format!("Дело {id}"),
            notes: None,
            status: status.into(),
            contexts: vec![],
            project_id: None,
            energy: None,
            estimate_min: None,
            due: due_v.and_then(due),
            defer_until: None,
            waiting_on: None,
            waiting_person_id: None,
            inbox_id: None,
            created_at: format!("2026-11-2{id}T10:00:00.000000Z"),
            updated_at: "2026-11-20T10:00:00.000000Z".into(),
            completed_at: None,
            planned_start: None,
            blocked_by: Vec::new(),
        }
    }

    #[test]
    fn sections_are_computed_by_code() {
        let mut w = item("5", "waiting", Some("2026-11-30"));
        w.waiting_on = Some("Олег".into());
        let items = vec![
            item("1", "next", Some("2026-11-30")),
            item("2", "next", Some("2026-12-01T15:00:00+03:00")),
            item("3", "next", None),
            item("4", "next", Some("2026-12-10")),
            w,
            item("6", "done", Some("2026-11-29")),
        ];
        let d = build(
            &now(),
            Facts {
                items,
                ..Facts::default()
            },
            false,
        );
        let ids = |v: &[TaskItem]| v.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&d.overdue), ["1"]);
        assert_eq!(ids(&d.due_today), ["2"]);
        assert_eq!(ids(&d.waiting_due), ["5"]);
        let s: Vec<_> = d.suggested.iter().map(|a| a.item.id.as_str()).collect();
        assert_eq!(s, ["4", "3"], "not repeated from the dated sections");
        assert_eq!(d.weekday, "tue");
        let text = render(&d, Lang::Ru);
        assert!(text.starts_with("Сводка на вторник, 1 декабря."), "{text}");
        assert!(text.contains("Дело 1 — срок был 30 ноября"), "{text}");
        assert!(text.contains("Дело 2 — до 15:00"), "{text}");
        assert!(text.contains("Олег: Дело 5 — контроль 30 ноября"), "{text}");
        assert!(text.contains("Календарь не подключён."), "{text}");
    }

    #[test]
    fn suggestions_capped_at_five() {
        let items: Vec<TaskItem> = (1..=8)
            .map(|i| item(&i.to_string(), "next", None))
            .collect();
        let d = build(
            &now(),
            Facts {
                items,
                ..Facts::default()
            },
            true,
        );
        assert_eq!(d.suggested.len(), 5);
        assert!(render(&d, Lang::Ru).contains("тихий день"));
        assert!(render(&d, Lang::En).contains("a quiet day"));
    }

    #[test]
    fn check_rejects_invented_numbers() {
        let facts = "Сводка на вторник, 1 декабря.\n• 10:00–11:00 Планёрка";
        assert!(check("Во вторник, 1 декабря: планёрка в 10:00.", facts).is_ok());
        assert!(check("Планёрка в 10:30.", facts).is_err());
        assert!(check("  ", facts).is_err());
    }

    #[test]
    fn every_tone_has_a_style_and_forbids_pressure() {
        for t in [Tone::Neutral, Tone::Supportive, Tone::Business, Tone::Coach] {
            let p = system_prompt(t, Lang::Ru);
            assert!(p.contains(tone_name(t)), "{p}");
            assert!(p.contains("never shame"), "{p}");
        }
    }
}
