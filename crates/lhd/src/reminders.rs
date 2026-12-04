//! Reminders (spec: reminders; add-reminders design; concept §5.13, §5.15).
//!
//! Four kinds go through one delivery policy computed by code ([`decide`]):
//! explicit reminders the user asked for («напомни завтра в 10 позвонить Олегу»; they work
//! with the productivity module off), action reminders (next actions with a due time,
//! `nudges.action_reminders`), follow-ups of waiting items with a time, and reminders about
//! goals without movement (job `goal_nudges`). Quiet hours hold a reminder until their end;
//! quiet days and the daily limit fold nudges into the next brief; channels are the app (SSE
//! `reminder`) and Telegram when listed; nothing is sent twice (a unique key per source and
//! moment) and nothing escalates. Reminders live in `lh.db`, so a restart or a sleeping Mac
//! loses none: a missed one is delivered once, late, when it is still relevant.

use std::sync::Arc;

use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp, ZonedDateTime};
use lh_core::i18n::Lang;
use lh_core::tr;
use lh_proto::reminders::{
    BriefReminder, GoalNudges, NewReminder, Reminder, ReminderDelivery, ReminderList,
};
use lh_proto::{SuggestedDate, TaskItem};
use tokio::sync::{Mutex, broadcast};

use crate::brief::{BriefChannel, day_text, hhmm, phrase_with, tone_style};
use crate::goals::Goals;
use crate::lists::{self, When};
use crate::modules::ModuleRegistry;
use crate::scheduler::{self, at, in_quiet, is_quiet_day, next_after, quiet};
use crate::settings::{ActionReminders, Channel, NudgeSettings, StalledFrequency, Tone};
use crate::store::reminders::ReminderRow;
use crate::store::{Store, StoreError};
use crate::temporal::TimeCtx;

pub const MODULE: &str = "productivity";
/// A reminder this late is `late`.
pub const GRACE_US: i64 = scheduler::GRACE_US;
/// Derived reminders are planned for moments from a day back to two days ahead.
pub const SYNC_BACK_US: i64 = 24 * 3600 * 1_000_000;
pub const SYNC_AHEAD_US: i64 = 48 * 3600 * 1_000_000;
/// Longest reminder text.
pub const MAX_TEXT_CHARS: usize = 500;
pub const LIST_DEFAULT: usize = 50;
pub const LIST_MAX: usize = 500;
/// Folded reminders shown in one brief.
pub const BRIEF_MAX: usize = 20;

#[derive(Debug, Clone, PartialEq)]
pub enum ReminderError {
    Invalid(String),
    NotFound(String),
    Conflict(String),
    Internal(String),
}

impl ReminderError {
    pub fn code(&self) -> &'static str {
        match self {
            ReminderError::Invalid(_) => "invalid_request",
            ReminderError::NotFound(_) => "not_found",
            ReminderError::Conflict(_) => "conflict",
            ReminderError::Internal(_) => "internal",
        }
    }
}

impl std::fmt::Display for ReminderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReminderError::Invalid(m)
            | ReminderError::NotFound(m)
            | ReminderError::Conflict(m)
            | ReminderError::Internal(m) => write!(f, "{m}"),
        }
    }
}

impl From<StoreError> for ReminderError {
    fn from(e: StoreError) -> Self {
        ReminderError::Internal(e.to_string())
    }
}

pub type Result<T, E = ReminderError> = std::result::Result<T, E>;

/// What the policy says about a reminder that is due.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Deliver,
    /// Inside the quiet hours: try again at this moment (their end).
    Hold(Timestamp),
    /// Into the next brief, with the reason.
    ToBrief(&'static str),
}

/// The delivery policy (concept §5.15), pure:
/// - inside the quiet hours every reminder waits for their end, except an explicit reminder
///   the user set inside them on purpose and that is on time;
/// - explicit reminders are never folded: no quiet days, no daily limit;
/// - nudges (action, waiting, goal) go to the next brief on a quiet day, when the daily limit
///   is reached (`sent_today` nudges already delivered) or when no channel but the brief is set.
pub fn decide(
    explicit: bool,
    on_purpose_in_quiet: bool,
    now: &ZonedDateTime,
    n: &NudgeSettings,
    channels: &[Channel],
    sent_today: u32,
) -> Verdict {
    let (from, to) = quiet(n);
    if in_quiet(now.time(), from, to) && !(explicit && on_purpose_in_quiet) {
        return Verdict::Hold(next_after(now.timestamp(), to, now.time_zone()));
    }
    if explicit {
        return Verdict::Deliver;
    }
    if !channels.contains(&Channel::App) && !channels.contains(&Channel::Telegram) {
        return Verdict::ToBrief("no_channel");
    }
    if is_quiet_day(now.date(), n) {
        return Verdict::ToBrief("quiet_day");
    }
    if sent_today >= n.daily_limit {
        return Verdict::ToBrief("daily_limit");
    }
    Verdict::Deliver
}

/// The moment of a stored date: a datetime as is; a day at the end of the quiet hours.
pub fn moment(
    d: &SuggestedDate,
    n: &NudgeSettings,
    zone: &jiff::tz::TimeZone,
) -> Option<Timestamp> {
    Some(match lists::when(d)? {
        When::At(ts) => ts,
        When::Day(day) => at(day, quiet(n).1, zone),
    })
}

/// Split «напомни завтра в 10 позвонить Олегу» into the time phrase and the rest, by the
/// temporal rules; `None` when the text has no time phrase.
pub fn split_phrase(text: &str) -> Option<(String, String)> {
    let mut rest = text.trim();
    let lower = rest.to_lowercase();
    for p in [
        "напомни мне",
        "напомните мне",
        "напомнить мне",
        "напомни",
        "напомните",
        "напомнить",
        "remind me to",
        "remind me",
    ] {
        if lower.starts_with(p) {
            let skip: usize = rest
                .chars()
                .take(p.chars().count())
                .map(char::len_utf8)
                .sum();
            rest = rest[skip..].trim_start_matches([',', ':', ' ']);
            break;
        }
    }
    let parsed = lh_time::parse::parse_rules(rest);
    let first = parsed.found.first()?;
    let last = parsed.found.last()?;
    let when = rest[first.start..last.end].trim().to_string();
    let what = format!("{} {}", &rest[..first.start], &rest[last.end..]);
    let what = what
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches([',', ' ', ':', '-', '—'])
        .to_string();
    if when.is_empty() || what.is_empty() {
        return None;
    }
    Some((when, what))
}

/// When a reminder is shown: `HH:MM` today, else `3 декабря HH:MM`.
pub fn when_text(due: Timestamp, now: &ZonedDateTime, lang: Lang) -> String {
    let (d, time) = hhmm(due, now);
    if d == now.date() {
        time
    } else {
        format!("{} {time}", day_text(d, lang))
    }
}

/// The text sent to a channel.
pub fn message(r: &Reminder, now: &ZonedDateTime, lang: Lang) -> String {
    match r.due.parse::<Timestamp>() {
        Ok(due) if r.late => tr!(
            lang,
            "reminder.message_late",
            when = when_text(due, now, lang),
            text = r.text
        ),
        _ => tr!(lang, "reminder.message", text = r.text),
    }
}

fn wire(ts: Timestamp, zone: &jiff::tz::TimeZone) -> String {
    ts.to_zoned_datetime(zone.clone())
        .strftime("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}

fn ts(us: i64) -> Timestamp {
    Timestamp::from_microsecond(us).unwrap_or(Timestamp::UNIX_EPOCH)
}

fn parse_tone(s: &str) -> Option<Tone> {
    serde_json::from_value(serde_json::Value::String(s.into())).ok()
}

fn parse_frequency(s: &str) -> Option<StalledFrequency> {
    serde_json::from_value(serde_json::Value::String(s.into())).ok()
}

fn parse_channel(s: &str) -> Option<Channel> {
    serde_json::from_value(serde_json::Value::String(s.into())).ok()
}

/// Days between goal reminders, `None` for «only in the weekly review».
pub fn period_days(f: StalledFrequency) -> Option<i64> {
    match f {
        StalledFrequency::ReviewOnly => None,
        StalledFrequency::Weekly => Some(7),
        StalledFrequency::Every3Days => Some(3),
        StalledFrequency::Daily => Some(1),
    }
}

/// Derived reminders for task items at `now` (pure): `(dedupe key, item id, due value, fire
/// moment, text, kind)`; the key is the item and its due value, so a changed lead time does
/// not remind twice for next actions with a due time (`action_reminders`) and waiting items with
/// a follow-up time, firing between a day ago and two days ahead.
pub fn derived(
    items: &[TaskItem],
    now: &ZonedDateTime,
    n: &NudgeSettings,
    lang: Lang,
) -> Vec<(String, String, String, Timestamp, String, &'static str)> {
    let mut out = Vec::new();
    let now_us = now.timestamp().as_microsecond();
    let window = |fire: Timestamp| {
        let f = fire.as_microsecond();
        f >= now_us - SYNC_BACK_US && f <= now_us + SYNC_AHEAD_US
    };
    for it in items {
        let Some(due) = it.due.as_ref() else { continue };
        let Some(When::At(at_ts)) = lists::when(due) else {
            continue;
        };
        let value = due.value.clone().unwrap_or_default();
        match it.status.as_str() {
            "next" => {
                let lead = match n.action_reminders {
                    ActionReminders::Off => continue,
                    ActionReminders::AtTime => 0,
                    ActionReminders::Before => n.action_lead_min,
                };
                let fire = at_ts - SignedDuration::from_mins(lead as i64);
                if !window(fire) {
                    continue;
                }
                let text = if lead == 0 {
                    tr!(lang, "reminder.action_at", title = it.title)
                } else {
                    tr!(lang, "reminder.action_before", n = lead, title = it.title)
                };
                out.push((
                    format!("action:{}:{value}", it.id),
                    it.id.clone(),
                    value,
                    fire,
                    text,
                    "action",
                ));
            }
            "waiting" => {
                if !window(at_ts) {
                    continue;
                }
                let text = match &it.waiting_on {
                    Some(w) => tr!(lang, "reminder.waiting", who = w, title = it.title),
                    None => tr!(lang, "reminder.waiting_nobody", title = it.title),
                };
                out.push((
                    format!("waiting:{}:{value}", it.id),
                    it.id.clone(),
                    value,
                    at_ts,
                    text,
                    "waiting",
                ));
            }
            _ => {}
        }
    }
    out
}

/// System prompt for phrasing a goal reminder.
pub fn goal_system_prompt(tone: Tone, lang: Lang) -> String {
    format!(
        "You phrase one short reminder about a goal for Little Helper, a personal assistant, in \
         {}. Tone — {}. Rules: one or two sentences; keep the goal's name, the number of days and \
         the next action; do not add, drop or change any number or date; never shame, guilt or \
         pressure the user; plain text. Answer with the reminder only.",
        match lang {
            Lang::Ru => "Russian",
            Lang::En => "English",
        },
        tone_style(tone)
    )
}

/// Reminders: create, plan, deliver, list.
pub struct Reminders {
    store: Store,
    time: Arc<TimeCtx>,
    modules: Arc<ModuleRegistry>,
    goals: Arc<Goals>,
    telegram: Arc<dyn BriefChannel>,
    events: broadcast::Sender<Reminder>,
    busy: Mutex<()>,
}

impl Reminders {
    pub fn new(
        store: Store,
        time: Arc<TimeCtx>,
        modules: Arc<ModuleRegistry>,
        goals: Arc<Goals>,
        telegram: Arc<dyn BriefChannel>,
    ) -> Reminders {
        Reminders {
            store,
            time,
            modules,
            goals,
            telegram,
            events: broadcast::channel(64).0,
            busy: Mutex::new(()),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Reminder> {
        self.events.subscribe()
    }

    fn module_on(&self) -> bool {
        self.modules
            .active(&self.time.settings.current())
            .allows(MODULE, None)
    }

    fn now(&self) -> ZonedDateTime {
        self.time.now()
    }

    /// Now in the user's zone (approval texts).
    pub fn now_for_preview(&self) -> ZonedDateTime {
        self.time.now()
    }

    /// Whether a moment falls inside the quiet hours (local time).
    pub fn in_quiet_hours(&self, t: Timestamp) -> bool {
        let (from, to) = quiet(&self.time.settings.current().nudges);
        in_quiet(t.to_zoned_datetime(self.time.zone()).time(), from, to)
    }

    /// Text and moment of an explicit reminder (rules only, no memory: tool previews).
    pub fn preview(
        &self,
        req: &NewReminder,
        prefs: &lh_time::Prefs,
    ) -> Result<(String, String, Timestamp)> {
        let text = req.text.trim();
        let (when, what) = match req.when.as_deref().map(str::trim).filter(|w| !w.is_empty()) {
            Some(w) => (w.to_string(), text.to_string()),
            None => split_phrase(text).ok_or_else(|| {
                ReminderError::Invalid(format!(
                    "no time in «{text}»: say when, e.g. «завтра в 10 позвонить Олегу», or pass `when`"
                ))
            })?,
        };
        if what.is_empty() {
            return Err(ReminderError::Invalid("`text` must not be empty".into()));
        }
        let n = what.chars().count();
        if n > MAX_TEXT_CHARS {
            return Err(ReminderError::Invalid(format!(
                "`text` has {n} characters; the limit is {MAX_TEXT_CHARS}"
            )));
        }
        let now = self.now();
        let d = crate::clarify::edit_due(&when, &now, prefs)
            .map_err(|e| ReminderError::Invalid(e.to_string()))?;
        let s = self.time.settings.current();
        let due = moment(&d, &s.nudges, now.time_zone())
            .ok_or_else(|| ReminderError::Invalid(format!("cannot read the time «{when}»")))?;
        if due.as_microsecond() < now.timestamp().as_microsecond() - 60_000_000 {
            return Err(ReminderError::Invalid(format!(
                "«{when}» is {} — already in the past",
                wire(due, now.time_zone())
            )));
        }
        Ok((what, when, due))
    }

    /// `POST /v1/reminders`: an explicit reminder (works with the module off).
    pub async fn add(&self, req: NewReminder) -> Result<Reminder> {
        let prefs = self.time.prefs().await;
        let (text, when, due) = self.preview(&req, &prefs)?;
        let zone = self.time.zone();
        let id = uuid::Uuid::now_v7().to_string();
        let r = Reminder {
            id: id.clone(),
            kind: "explicit".into(),
            text,
            source_id: None,
            due: wire(due, &zone),
            when_text: Some(when),
            status: "scheduled".into(),
            reason: None,
            held_until: None,
            late: false,
            created_at: self.store.db().stamp(),
            delivered_at: None,
            deliveries: vec![],
        };
        let row = ReminderRow {
            reminder: r.clone(),
            due_us: due.as_microsecond(),
            next_us: due.as_microsecond(),
            delivered_us: None,
            dedupe: format!("explicit:{id}"),
        };
        self.store.call(move |db| db.insert_reminder(&row)).await?;
        Ok(r)
    }

    pub async fn get(&self, id: &str) -> Result<Reminder> {
        let key = id.to_string();
        self.store
            .call(move |db| db.get_reminder(&key))
            .await?
            .map(|r| r.reminder)
            .ok_or_else(|| ReminderError::NotFound(format!("reminder {id} not found")))
    }

    /// `GET /v1/reminders?status=a,b&limit=`: newest planned first.
    pub async fn list(&self, status: Option<&str>, limit: Option<usize>) -> Result<ReminderList> {
        let statuses: Vec<String> = status
            .unwrap_or("")
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        for s in &statuses {
            if !lh_proto::reminders::REMINDER_STATUSES.contains(&s.as_str()) {
                return Err(ReminderError::Invalid(format!(
                    "unknown status `{s}`; expected some of: {}",
                    lh_proto::reminders::REMINDER_STATUSES.join(", ")
                )));
            }
        }
        let limit = limit.unwrap_or(LIST_DEFAULT).clamp(1, LIST_MAX);
        let rows = self
            .store
            .call(move |db| {
                let refs: Vec<&str> = statuses.iter().map(String::as_str).collect();
                db.list_reminders(&refs, limit)
            })
            .await?;
        Ok(ReminderList {
            reminders: rows.into_iter().map(|r| r.reminder).collect(),
        })
    }

    /// `DELETE /v1/reminders/{id}`: cancel one that has not gone out.
    pub async fn cancel(&self, id: &str) -> Result<Reminder> {
        let _one = self.busy.lock().await;
        let key = id.to_string();
        let mut row = self
            .store
            .call(move |db| db.get_reminder(&key))
            .await?
            .ok_or_else(|| ReminderError::NotFound(format!("reminder {id} not found")))?;
        if !["scheduled", "held", "folded"].contains(&row.reminder.status.as_str()) {
            return Err(ReminderError::Conflict(format!(
                "reminder {id} is already {}",
                row.reminder.status
            )));
        }
        row.reminder.status = "cancelled".into();
        row.reminder.reason = Some("user".into());
        self.put(row.clone()).await?;
        Ok(row.reminder)
    }

    async fn put(&self, row: ReminderRow) -> Result<()> {
        self.store.call(move |db| db.update_reminder(&row)).await?;
        Ok(())
    }

    /// A goal's own reminder settings.
    pub async fn goal_nudges(&self, goal_id: &str) -> Result<GoalNudges> {
        self.goals
            .get(goal_id)
            .await
            .map_err(|e| ReminderError::NotFound(e.to_string()))?;
        let key = goal_id.to_string();
        Ok(self
            .store
            .call(move |db| db.goal_nudges(&key))
            .await?
            .unwrap_or_default())
    }

    /// `PUT /v1/goals/{id}/nudges`: replace the goal's overrides (validated).
    pub async fn set_goal_nudges(&self, goal_id: &str, g: GoalNudges) -> Result<GoalNudges> {
        self.goals
            .get(goal_id)
            .await
            .map_err(|e| ReminderError::NotFound(e.to_string()))?;
        if let Some(t) = &g.tone
            && parse_tone(t).is_none()
        {
            return Err(ReminderError::Invalid(format!(
                "unknown tone `{t}`; expected neutral, supportive, business or coach"
            )));
        }
        if let Some(f) = &g.frequency
            && parse_frequency(f).is_none()
        {
            return Err(ReminderError::Invalid(format!(
                "unknown frequency `{f}`; expected review_only, weekly, every3_days or daily"
            )));
        }
        for c in g.channels.iter().flatten() {
            if !matches!(c.as_str(), "app" | "telegram" | "brief") {
                return Err(ReminderError::Invalid(format!(
                    "unknown channel `{c}`; expected app, telegram or brief"
                )));
            }
        }
        let key = goal_id.to_string();
        let v = g.clone();
        self.store
            .call(move |db| db.put_goal_nudges(&key, &v))
            .await?;
        Ok(g)
    }

    /// The `goal_nudges` job: one reminder per stalled active goal whose frequency is due.
    /// Returns how many were planned.
    pub async fn plan_goal_nudges(&self) -> Result<u32> {
        if !self.goals.enabled() {
            return Ok(0);
        }
        let s = self.time.settings.current();
        let lang = s.ui.language;
        let now = self.now();
        let zone = self.time.zone();
        let list = self
            .goals
            .list("active")
            .await
            .map_err(|e| ReminderError::Internal(e.to_string()))?;
        let mut n = 0;
        for g in list.goals.into_iter().filter(|g| g.progress.stalled) {
            let id = g.goal.id.clone();
            let key = id.clone();
            let (over, last) = self
                .store
                .call(move |db| Ok((db.goal_nudges(&key)?, db.last_reminder_due("goal", &key)?)))
                .await?;
            let over = over.unwrap_or_default();
            let freq = over
                .frequency
                .as_deref()
                .and_then(parse_frequency)
                .unwrap_or(s.nudges.stalled_frequency);
            let Some(period) = period_days(freq) else {
                continue;
            };
            if let Some(last) = last {
                let d: Date = ts(last).to_zoned_datetime(zone.clone()).date();
                if (now.date() - d).get_days() < period as i32 {
                    continue;
                }
            }
            let tone = over
                .tone
                .as_deref()
                .and_then(parse_tone)
                .unwrap_or(s.nudges.tone);
            let days = g.progress.days_without_movement;
            let plain = match &g.next_action {
                Some(a) => tr!(
                    lang,
                    "reminder.goal",
                    goal = g.goal.title,
                    days = days,
                    next = a.title
                ),
                None => tr!(
                    lang,
                    "reminder.goal_no_next",
                    goal = g.goal.title,
                    days = days
                ),
            };
            let (_, phrased) =
                phrase_with(&self.time, &goal_system_prompt(tone, lang), &plain).await;
            let text = phrased.unwrap_or_else(|why| {
                tracing::info!("goal reminder: plain text used: {why}");
                plain
            });
            let rid = uuid::Uuid::now_v7().to_string();
            let due = now.timestamp();
            let row = ReminderRow {
                reminder: Reminder {
                    id: rid,
                    kind: "goal".into(),
                    text,
                    source_id: Some(id.clone()),
                    due: wire(due, &zone),
                    when_text: None,
                    status: "scheduled".into(),
                    reason: None,
                    held_until: None,
                    late: false,
                    created_at: self.store.db().stamp(),
                    delivered_at: None,
                    deliveries: vec![],
                },
                due_us: due.as_microsecond(),
                next_us: due.as_microsecond(),
                delivered_us: None,
                dedupe: format!("goal:{id}:{}", now.date()),
            };
            if self.store.call(move |db| db.insert_reminder(&row)).await? {
                n += 1;
            }
        }
        Ok(n)
    }

    /// Plan reminders of task items (module on).
    async fn sync_items(&self) -> Result<()> {
        if !self.module_on() {
            return Ok(());
        }
        let s = self.time.settings.current();
        let now = self.now();
        let zone = self.time.zone();
        let items = self.store.call(|db| db.list_tasks(None)).await?;
        let stamp = self.store.db().stamp();
        for (dedupe, item, value, fire, text, kind) in
            derived(&items, &now, &s.nudges, s.ui.language)
        {
            let row = ReminderRow {
                reminder: Reminder {
                    id: uuid::Uuid::now_v7().to_string(),
                    kind: kind.into(),
                    text,
                    source_id: Some(item),
                    due: wire(fire, &zone),
                    when_text: Some(value),
                    status: "scheduled".into(),
                    reason: None,
                    held_until: None,
                    late: false,
                    created_at: stamp.clone(),
                    delivered_at: None,
                    deliveries: vec![],
                },
                due_us: fire.as_microsecond(),
                next_us: fire.as_microsecond(),
                delivered_us: None,
                dedupe,
            };
            self.store.call(move |db| db.insert_reminder(&row)).await?;
        }
        Ok(())
    }

    /// Why a due reminder is no longer relevant, if it is not.
    async fn stale(&self, r: &Reminder) -> Result<Option<&'static str>> {
        match r.kind.as_str() {
            "explicit" => Ok(None),
            "action" | "waiting" => {
                if !self.module_on() {
                    return Ok(Some("module_off"));
                }
                let id = r.source_id.clone().unwrap_or_default();
                let it = self.store.call(move |db| db.get_task(&id)).await?;
                let want = if r.kind == "action" {
                    "next"
                } else {
                    "waiting"
                };
                let same = it.is_some_and(|it| {
                    it.status == want && it.due.and_then(|d| d.value) == r.when_text
                });
                Ok((!same).then_some("changed"))
            }
            "goal" => {
                if !self.goals.enabled() {
                    return Ok(Some("module_off"));
                }
                let id = r.source_id.clone().unwrap_or_default();
                let still = self
                    .goals
                    .list("active")
                    .await
                    .map_err(|e| ReminderError::Internal(e.to_string()))?
                    .goals
                    .into_iter()
                    .any(|g| g.goal.id == id && g.progress.stalled);
                Ok((!still).then_some("changed"))
            }
            _ => Ok(Some("changed")),
        }
    }

    /// Channels of a reminder: settings, or a goal's own.
    async fn channels(&self, r: &Reminder) -> Result<Vec<Channel>> {
        let s = self.time.settings.current();
        if r.kind == "goal"
            && let Some(id) = r.source_id.clone()
            && let Some(own) = self
                .store
                .call(move |db| db.goal_nudges(&id))
                .await?
                .and_then(|g| g.channels)
        {
            return Ok(own.iter().filter_map(|c| parse_channel(c)).collect());
        }
        Ok(s.nudges.channels)
    }

    /// Deliver, hold, fold or cancel every due reminder. Returns `(id, status)` of each one
    /// looked at (tests).
    pub async fn tick(&self) -> Vec<(String, String)> {
        let _one = self.busy.lock().await;
        if let Err(e) = self.sync_items().await {
            tracing::warn!("reminders: cannot plan item reminders: {e}");
        }
        match self.run_due().await {
            Ok(v) => v,
            Err(e) => {
                tracing::warn!("reminders: {e}");
                Vec::new()
            }
        }
    }

    async fn run_due(&self) -> Result<Vec<(String, String)>> {
        let now = self.now();
        let now_us = now.timestamp().as_microsecond();
        let zone = self.time.zone();
        let due = self.store.call(move |db| db.due_reminders(now_us)).await?;
        let mut out = Vec::new();
        for mut row in due {
            let s = self.time.settings.current();
            let r = &mut row.reminder;
            if let Some(why) = self.stale(r).await? {
                r.status = "cancelled".into();
                r.reason = Some(why.into());
                out.push((r.id.clone(), "cancelled".to_string()));
                self.put(row).await?;
                continue;
            }
            r.late = now_us - row.due_us > GRACE_US;
            let explicit = r.kind == "explicit";
            let (from, to) = quiet(&s.nudges);
            let due_local = ts(row.due_us).to_zoned_datetime(zone.clone());
            let on_purpose = explicit && !r.late && in_quiet(due_local.time(), from, to);
            let channels = self.channels(r).await?;
            let day = now.date();
            let start = at(day, jiff::civil::Time::midnight(), &zone).as_microsecond();
            let end = at(
                day.tomorrow().unwrap_or(day),
                jiff::civil::Time::midnight(),
                &zone,
            )
            .as_microsecond();
            let sent = self
                .store
                .call(move |db| db.nudges_delivered(start, end))
                .await?;
            match decide(explicit, on_purpose, &now, &s.nudges, &channels, sent) {
                Verdict::Hold(until) => {
                    r.status = "held".into();
                    r.reason = Some("quiet_hours".into());
                    r.held_until = Some(wire(until, &zone));
                    row.next_us = until.as_microsecond();
                }
                Verdict::ToBrief(why) => {
                    r.status = "folded".into();
                    r.reason = Some(why.into());
                }
                Verdict::Deliver => {
                    let lang = s.ui.language;
                    let mut deliveries = Vec::new();
                    if explicit || channels.contains(&Channel::App) {
                        deliveries.push(ReminderDelivery {
                            channel: "app".into(),
                            status: "delivered".into(),
                            error: None,
                        });
                    }
                    if channels.contains(&Channel::Telegram) {
                        let res = self.telegram.send_text(&message(r, &now, lang)).await;
                        if let Err(e) = &res {
                            tracing::warn!("reminder: telegram delivery failed: {e}");
                        }
                        deliveries.push(ReminderDelivery {
                            channel: "telegram".into(),
                            status: if res.is_ok() { "delivered" } else { "failed" }.into(),
                            error: res.err(),
                        });
                    }
                    r.status = "delivered".into();
                    r.reason = None;
                    r.delivered_at = Some(wire(now.timestamp(), &zone));
                    r.deliveries = deliveries;
                    row.delivered_us = Some(now_us);
                    let _ = self.events.send(r.clone());
                }
            }
            out.push((r.id.clone(), r.status.clone()));
            self.put(row).await?;
        }
        Ok(out)
    }

    /// Folded reminders for a brief.
    pub async fn folded(&self) -> Result<Vec<BriefReminder>> {
        let rows = self
            .store
            .call(|db| db.list_reminders(&["folded"], BRIEF_MAX))
            .await?;
        let mut v: Vec<BriefReminder> = rows
            .into_iter()
            .map(|r| BriefReminder {
                id: r.reminder.id,
                kind: r.reminder.kind,
                text: r.reminder.text,
                due: r.reminder.due,
            })
            .collect();
        v.sort_by(|a, b| a.due.cmp(&b.due));
        Ok(v)
    }

    /// These folded reminders were shown in a brief.
    pub async fn mark_briefed(&self, ids: &[String]) -> Result<()> {
        let _one = self.busy.lock().await;
        for id in ids {
            let key = id.clone();
            if let Some(mut row) = self.store.call(move |db| db.get_reminder(&key)).await?
                && row.reminder.status == "folded"
            {
                row.reminder.status = "briefed".into();
                self.put(row).await?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Weekday;

    fn z(s: &str) -> ZonedDateTime {
        s.parse().unwrap()
    }

    fn n() -> NudgeSettings {
        NudgeSettings::default()
    }

    const APP: &[Channel] = &[Channel::App, Channel::Brief];

    #[test]
    fn nudge_on_a_weekday_afternoon_is_delivered() {
        let now = z("2026-12-01T14:00:00+03:00[Europe/Moscow]");
        assert_eq!(decide(false, false, &now, &n(), APP, 0), Verdict::Deliver);
        assert_eq!(decide(true, false, &now, &n(), APP, 0), Verdict::Deliver);
    }

    #[test]
    fn quiet_hours_hold_until_their_end() {
        let now = z("2026-12-01T22:30:00+03:00[Europe/Moscow]");
        let nine = "2026-12-02T06:00:00Z".parse().unwrap();
        assert_eq!(
            decide(false, false, &now, &n(), APP, 0),
            Verdict::Hold(nine)
        );
        // explicit, but not set inside the quiet hours (late after sleep): held too
        assert_eq!(decide(true, false, &now, &n(), APP, 0), Verdict::Hold(nine));
        // explicit and set for 22:30 on purpose: delivered
        assert_eq!(decide(true, true, &now, &n(), APP, 0), Verdict::Deliver);
        // early morning: the end is the same day
        let early = z("2026-12-02T07:10:00+03:00[Europe/Moscow]");
        assert_eq!(
            decide(false, false, &early, &n(), APP, 0),
            Verdict::Hold(nine)
        );
    }

    #[test]
    fn quiet_hours_end_across_a_dst_change() {
        // Berlin, night of 2026-03-28/29: 09:00 on the 29th is CEST (07:00Z).
        let now = z("2026-03-28T23:30:00+01:00[Europe/Berlin]");
        assert_eq!(
            decide(false, false, &now, &n(), APP, 0),
            Verdict::Hold("2026-03-29T07:00:00Z".parse().unwrap())
        );
        // Night of 2026-10-24/25: 09:00 on the 25th is CET (08:00Z).
        let now = z("2026-10-24T23:30:00+02:00[Europe/Berlin]");
        assert_eq!(
            decide(false, false, &now, &n(), APP, 0),
            Verdict::Hold("2026-10-25T08:00:00Z".parse().unwrap())
        );
    }

    #[test]
    fn weekends_are_brief_only_for_nudges() {
        let sat = z("2026-12-05T12:00:00+03:00[Europe/Moscow]");
        assert_eq!(
            decide(false, false, &sat, &n(), APP, 0),
            Verdict::ToBrief("quiet_day")
        );
        assert_eq!(decide(true, false, &sat, &n(), APP, 0), Verdict::Deliver);
        let mut weekdays = n();
        weekdays.quiet_days = vec![Weekday::Wed];
        assert_eq!(
            decide(false, false, &sat, &weekdays, APP, 0),
            Verdict::Deliver
        );
    }

    #[test]
    fn daily_limit_folds_the_rest() {
        let now = z("2026-12-01T14:00:00+03:00[Europe/Moscow]");
        assert_eq!(decide(false, false, &now, &n(), APP, 2), Verdict::Deliver);
        assert_eq!(
            decide(false, false, &now, &n(), APP, 3),
            Verdict::ToBrief("daily_limit")
        );
        assert_eq!(decide(true, false, &now, &n(), APP, 9), Verdict::Deliver);
        let mut zero = n();
        zero.daily_limit = 0;
        assert_eq!(
            decide(false, false, &now, &zero, APP, 0),
            Verdict::ToBrief("daily_limit")
        );
    }

    #[test]
    fn brief_only_channel_folds() {
        let now = z("2026-12-01T14:00:00+03:00[Europe/Moscow]");
        assert_eq!(
            decide(false, false, &now, &n(), &[Channel::Brief], 0),
            Verdict::ToBrief("no_channel")
        );
        assert_eq!(
            decide(false, false, &now, &n(), &[Channel::Telegram], 0),
            Verdict::Deliver
        );
    }

    #[test]
    fn phrase_split() {
        assert_eq!(
            split_phrase("напомни завтра в 10 позвонить Олегу"),
            Some(("завтра в 10".into(), "позвонить Олегу".into()))
        );
        assert_eq!(
            split_phrase("Купить хлеб в пятницу"),
            Some(("в пятницу".into(), "Купить хлеб".into()))
        );
        assert_eq!(split_phrase("позвонить Олегу"), None);
        assert_eq!(split_phrase("напомни завтра"), None);
    }

    fn item(id: &str, status: &str, due: &str) -> TaskItem {
        TaskItem {
            id: id.into(),
            title: format!("Дело {id}"),
            notes: None,
            status: status.into(),
            contexts: vec![],
            project_id: None,
            energy: None,
            estimate_min: None,
            due: Some(SuggestedDate {
                text: due.into(),
                value: Some(due.into()),
                ..SuggestedDate::default()
            }),
            defer_until: None,
            waiting_on: Some("Олег".into()),
            waiting_person_id: None,
            inbox_id: None,
            created_at: String::new(),
            updated_at: String::new(),
            completed_at: None,
            planned_start: None,
            blocked_by: Vec::new(),
        }
    }

    #[test]
    fn derived_reminders_for_timed_items_only() {
        let now = z("2026-12-01T09:00:00+03:00[Europe/Moscow]");
        let items = vec![
            item("a", "next", "2026-12-01T15:00:00+03:00"),
            item("b", "next", "2026-12-01"),
            item("c", "waiting", "2026-12-02T11:00:00+03:00"),
            item("d", "next", "2026-12-10T15:00:00+03:00"),
            item("e", "done", "2026-12-01T15:00:00+03:00"),
            item("f", "next", "2026-11-20T15:00:00+03:00"),
        ];
        let mut s = n();
        let v = derived(&items, &now, &s, Lang::Ru);
        let keys: Vec<&str> = v.iter().map(|x| x.0.as_str()).collect();
        assert_eq!(
            keys,
            [
                "action:a:2026-12-01T15:00:00+03:00",
                "waiting:c:2026-12-02T11:00:00+03:00"
            ],
            "date-only, far, done and old items have none"
        );
        assert_eq!(v[0].4, "Пора: Дело a");
        assert_eq!(v[1].4, "Пора напомнить (Олег): Дело c");
        s.action_reminders = ActionReminders::Before;
        let v = derived(&items, &now, &s, Lang::Ru);
        assert_eq!(v[0].3, "2026-12-01T11:45:00Z".parse::<Timestamp>().unwrap());
        assert_eq!(v[0].4, "Через 15 мин: Дело a");
        s.action_reminders = ActionReminders::Off;
        assert_eq!(
            derived(&items, &now, &s, Lang::Ru).len(),
            1,
            "follow-ups stay"
        );
    }

    #[test]
    fn late_message_names_the_time() {
        let now = z("2026-12-02T09:00:00+03:00[Europe/Moscow]");
        let mut r = Reminder {
            id: "r".into(),
            kind: "explicit".into(),
            text: "позвонить Олегу".into(),
            source_id: None,
            due: "2026-12-01T22:00:00+03:00".into(),
            when_text: None,
            status: "scheduled".into(),
            reason: None,
            held_until: None,
            late: false,
            created_at: String::new(),
            delivered_at: None,
            deliveries: vec![],
        };
        assert_eq!(message(&r, &now, Lang::Ru), "Напоминание: позвонить Олегу");
        r.late = true;
        assert_eq!(
            message(&r, &now, Lang::Ru),
            "Напоминание (было на 1 декабря 22:00): позвонить Олегу"
        );
    }
}
