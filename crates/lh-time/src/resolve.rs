//! Deterministic resolver (spec: temporal, "Deterministic resolver"): expression + now + IANA
//! zone + preferences → exact date, instant, range, duration or RRULE, or the candidates when
//! the expression is ambiguous. Every bit of date arithmetic happens here, on `jiff`.

use jiff::civil::{Date, DateTime};
use jiff::tz::{AmbiguousOffset, TimeZone};
use jiff::{SignedDuration, Timestamp, ZonedDateTime};
use serde_json::{Value, json};

use crate::cal::{self, Lang, add_days, add_months, display_date, last_of_month, wd_index};
use crate::expr::{
    Amounts, DateSpec, Deadline, Freq, Kind, PartOfDay, Period, TemporalExpr, Wd, Which,
};
use crate::prefs::{Hm, NextRule, Prefs};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Granularity {
    Date,
    Datetime,
    /// The clock time is the user's default for a part of the day ("после обеда" → 14:00).
    PartOfDay,
}

impl Granularity {
    pub fn as_str(self) -> &'static str {
        match self {
            Granularity::Date => "date",
            Granularity::Datetime => "datetime",
            Granularity::PartOfDay => "part_of_day",
        }
    }
}

/// A calendar day or an instant in a zone.
#[derive(Debug, Clone, PartialEq)]
pub enum When {
    Day(Date),
    At(ZonedDateTime),
}

pub fn iso(z: &ZonedDateTime) -> String {
    z.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

impl When {
    pub fn date(&self) -> Date {
        match self {
            When::Day(d) => *d,
            When::At(z) => z.date(),
        }
    }

    /// `2026-12-03` or `2026-12-03T14:00:00+03:00`.
    pub fn value(&self) -> String {
        match self {
            When::Day(d) => d.to_string(),
            When::At(z) => iso(z),
        }
    }
}

/// One resolved value.
#[derive(Debug, Clone, PartialEq)]
pub struct Point {
    pub when: When,
    pub granularity: Granularity,
    /// Local wall time that does not move with the zone (dates, recurrences).
    pub floating: bool,
    pub past: bool,
    pub notes: Vec<String>,
    /// The same instant in the user's zone when the text named another zone.
    pub user_value: Option<ZonedDateTime>,
}

impl Point {
    pub fn value(&self) -> String {
        self.when.value()
    }

    pub fn weekday(&self) -> Wd {
        Wd::from_index(wd_index(self.when.date()))
    }

    /// `чт, 3 дек 2026, 14:00`.
    pub fn display(&self, lang: Lang) -> String {
        match &self.when {
            When::Day(d) => display_date(*d, lang),
            When::At(z) => format!("{}, {}", display_date(z.date(), lang), z.strftime("%H:%M")),
        }
    }

    pub fn to_json(&self, lang: Lang) -> Value {
        let mut v = json!({
            "value": self.value(),
            "granularity": self.granularity.as_str(),
            "weekday": cal::wd_name(self.weekday().index(), lang),
            "display": self.display(lang),
        });
        if self.floating {
            v["floating"] = json!(true);
        }
        if self.past {
            v["past"] = json!(true);
        }
        if !self.notes.is_empty() {
            v["notes"] = json!(self.notes);
        }
        if let Some(u) = &self.user_value {
            v["user_value"] = json!(iso(u));
        }
        v
    }
}

/// Which user rule would settle an ambiguity, and its value for each candidate.
#[derive(Debug, Clone, PartialEq)]
pub struct RuleChoice {
    pub key: String,
    pub values: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Resolution {
    Point(Point),
    Range {
        start: Point,
        end: Point,
    },
    Duration {
        /// ISO 8601 duration, e.g. `PT1H30M`.
        iso: String,
        /// Exact length; `None` for calendar lengths (months, years).
        seconds: Option<i64>,
        notes: Vec<String>,
    },
    Recurrence {
        rrule: String,
        /// The first occurrence from now on (DTSTART).
        first: Point,
        /// The first occurrences (at most 3).
        next: Vec<Point>,
        tz: String,
    },
    Ambiguous {
        candidates: Vec<Resolution>,
        /// Catalog key of the question to ask (`lh_core::i18n`), e.g. `time.q.morning_or_evening`;
        /// [`Resolution::question`] gives the text.
        question_key: &'static str,
        rule: Option<RuleChoice>,
    },
}

impl Resolution {
    /// The main value: the point, the range start, the first occurrence.
    pub fn primary(&self) -> Option<String> {
        match self {
            Resolution::Point(p) => Some(p.value()),
            Resolution::Range { start, .. } => Some(start.value()),
            Resolution::Recurrence { first, .. } => Some(first.value()),
            Resolution::Duration { iso, .. } => Some(iso.clone()),
            Resolution::Ambiguous { .. } => None,
        }
    }

    /// The clarifying question of an ambiguous resolution, in `lang`.
    pub fn question(&self, lang: Lang) -> Option<String> {
        match self {
            Resolution::Ambiguous { question_key, .. } => {
                Some(lh_core::i18n::t(lang, question_key).to_string())
            }
            _ => None,
        }
    }

    pub fn is_ambiguous(&self) -> bool {
        matches!(self, Resolution::Ambiguous { .. })
    }

    pub fn to_json(&self, lang: Lang) -> Value {
        match self {
            Resolution::Point(p) => p.to_json(lang),
            Resolution::Range { start, end } => json!({
                "kind": "range",
                "start": start.value(),
                "end": end.value(),
                "granularity": start.granularity.as_str(),
                "display": format!("{} – {}", start.display(lang), end.display(lang)),
            }),
            Resolution::Duration {
                iso,
                seconds,
                notes,
            } => {
                let mut v = json!({"kind": "duration", "iso": iso, "seconds": seconds});
                if !notes.is_empty() {
                    v["notes"] = json!(notes);
                }
                v
            }
            Resolution::Recurrence {
                rrule,
                first,
                next,
                tz,
            } => {
                let mut v = first.to_json(lang);
                v["kind"] = json!("recurrence");
                v["rrule"] = json!(rrule);
                v["next"] = json!(next.iter().map(Point::value).collect::<Vec<_>>());
                v["floating"] = json!(true);
                v["tz"] = json!(tz);
                v
            }
            Resolution::Ambiguous {
                candidates,
                question_key,
                rule,
            } => {
                let mut v = json!({
                    "ambiguous": candidates.iter().map(|c| c.to_json(lang)).collect::<Vec<_>>(),
                    "question": lh_core::i18n::t(lang, question_key),
                });
                if let Some(r) = rule {
                    v["rule"] = json!({"key": r.key, "values": r.values});
                }
                v
            }
        }
    }
}

type R<T> = Result<T, String>;

struct Ctx<'a> {
    now: ZonedDateTime,
    today: Date,
    tz: TimeZone,
    tz_name: String,
    prefs: &'a Prefs,
}

fn tz_name(tz: &TimeZone) -> String {
    tz.iana_name().unwrap_or("UTC").to_string()
}

impl<'a> Ctx<'a> {
    fn new(now: Timestamp, tz: TimeZone, prefs: &'a Prefs) -> Ctx<'a> {
        let now = now.to_zoned_datetime(tz.clone());
        Ctx {
            today: now.date(),
            tz_name: tz_name(&tz),
            now,
            tz,
            prefs,
        }
    }

    fn start_of_week(&self, d: Date) -> R<Date> {
        let back = (wd_index(d) + 7 - self.prefs.week_start.index()) % 7;
        add_days(d, -(back as i64))
    }

    fn day(&self, d: Date, notes: Vec<String>) -> Point {
        Point {
            when: When::Day(d),
            granularity: Granularity::Date,
            floating: true,
            past: d < self.today,
            notes,
            user_value: None,
        }
    }

    fn at(&self, z: ZonedDateTime, gran: Granularity, mut notes: Vec<String>) -> Point {
        notes.sort();
        notes.dedup();
        Point {
            past: z.timestamp() < self.now.timestamp(),
            when: When::At(z),
            granularity: gran,
            floating: false,
            notes,
            user_value: None,
        }
    }
}

/// Wall-clock date + time in `tz`: a time in a DST gap moves forward by the gap, a repeated
/// time takes the first occurrence (both noted).
fn localize(day: Date, t: Hm, tz: &TimeZone) -> R<(ZonedDateTime, Vec<String>)> {
    let (day, h) = if t.h == 24 {
        (add_days(day, 1)?, 0)
    } else {
        (day, t.h)
    };
    let dt = DateTime::new(day.year(), day.month(), day.day(), h, t.m, 0, 0)
        .map_err(|e| e.to_string())?;
    let amb = tz.to_ambiguous_zoned_datetime(dt);
    let mut notes = Vec::new();
    match amb.offset() {
        AmbiguousOffset::Gap { .. } => notes.push("dst_gap_shifted_forward".to_string()),
        AmbiguousOffset::Fold { .. } => {
            notes.push("dst_repeated_time_first_occurrence".to_string())
        }
        AmbiguousOffset::Unambiguous { .. } => {}
    }
    let z = amb.compatible().map_err(|e| e.to_string())?;
    Ok((z, notes))
}

/// Candidate clock readings and whether they come from a part-of-day default.
struct Times {
    list: Vec<Hm>,
    from_pod: bool,
}

impl Times {
    fn gran(&self) -> Granularity {
        if self.from_pod {
            Granularity::PartOfDay
        } else {
            Granularity::Datetime
        }
    }
}

fn time_candidates(e: &TemporalExpr, ctx: &Ctx) -> R<Option<Times>> {
    let pod = e.part_of_day;
    if let Some(t) = &e.time {
        let Hm { h, m } = Hm::parse(t)?;
        let list = match pod {
            Some(PartOfDay::Afternoon | PartOfDay::Evening) if (1..12).contains(&h) => {
                vec![Hm::new(h + 12, m)]
            }
            Some(PartOfDay::Night) => {
                if (6..12).contains(&h) {
                    vec![Hm::new(h + 12, m)]
                } else if h == 12 {
                    vec![Hm::new(0, m)]
                } else {
                    vec![Hm::new(h, m)]
                }
            }
            Some(PartOfDay::Morning) if h == 12 => vec![Hm::new(0, m)],
            None if e.hour12 == Some(true) && (1..=12).contains(&h) => {
                let low = Hm::new(h % 12, m);
                let high = Hm::new(h % 12 + 12, m);
                let (lo, hi) = ctx.prefs.day_hours;
                let inside: Vec<Hm> = [low, high]
                    .into_iter()
                    .filter(|c| lo <= *c && *c < hi)
                    .collect();
                if inside.len() == 1 {
                    inside
                } else {
                    vec![low, high]
                }
            }
            _ => vec![Hm::new(h, m)],
        };
        return Ok(Some(Times {
            list,
            from_pod: false,
        }));
    }
    Ok(pod.map(|p| Times {
        list: vec![ctx.prefs.pod(p)],
        from_pod: true,
    }))
}

fn one_or_many(
    points: Vec<Resolution>,
    question: &'static str,
    rule: Option<RuleChoice>,
) -> Resolution {
    if points.len() == 1 {
        points.into_iter().next().expect("one")
    } else {
        Resolution::Ambiguous {
            candidates: points,
            question_key: question,
            rule,
        }
    }
}

/// Every candidate day × every candidate time.
fn combine(
    days: &[Date],
    times: &Option<Times>,
    ctx: &Ctx,
    notes: &[String],
    question: &'static str,
    rule: Option<RuleChoice>,
) -> R<Resolution> {
    let mut points = Vec::new();
    for d in days {
        match times {
            None => points.push(Resolution::Point(ctx.day(*d, notes.to_vec()))),
            Some(t) => {
                for hm in &t.list {
                    let (z, more) = localize(*d, *hm, &ctx.tz)?;
                    let mut n = notes.to_vec();
                    n.extend(more);
                    points.push(Resolution::Point(ctx.at(z, t.gran(), n)));
                }
            }
        }
    }
    let rule = rule.filter(|r| r.values.len() == points.len());
    Ok(one_or_many(
        points,
        if question.is_empty() {
            "time.q.which_one"
        } else {
            question
        },
        rule,
    ))
}

fn parse_iso_date(s: &str) -> R<Date> {
    s.trim()
        .get(..10)
        .unwrap_or(s)
        .parse::<Date>()
        .map_err(|_| format!("bad date `{s}`, expected YYYY-MM-DD"))
}

fn resolve_absolute(e: &TemporalExpr, ctx: &Ctx) -> R<Resolution> {
    let times = time_candidates(e, ctx)?;
    let Some(spec) = &e.date else {
        let Some(t) = times else {
            return Err("absolute needs a date or a time".into());
        };
        // Time only: the next occurrence of each reading.
        let mut found = Vec::new();
        for hm in &t.list {
            let (z, _) = localize(ctx.today, *hm, &ctx.tz)?;
            let day = if z.timestamp() > ctx.now.timestamp() {
                ctx.today
            } else {
                add_days(ctx.today, 1)?
            };
            let (z, notes) = localize(day, *hm, &ctx.tz)?;
            found.push((z, notes));
        }
        found.sort_by_key(|(z, _)| z.timestamp());
        let points = found
            .into_iter()
            .map(|(z, n)| Resolution::Point(ctx.at(z, t.gran(), n)))
            .collect();
        return Ok(one_or_many(points, "time.q.morning_or_evening", None));
    };
    let (year, month, day) = match spec {
        DateSpec::Iso(s) => {
            let d = parse_iso_date(s)?;
            (
                Some(d.year() as i32),
                Some(d.month() as i32),
                d.day() as i32,
            )
        }
        DateSpec::Parts(p) => (
            p.year,
            p.month,
            p.day.ok_or("absolute date needs at least a day")?,
        ),
    };
    let mk = |y: i32, m: i32| -> Option<Date> {
        let y = i16::try_from(y).ok()?;
        let m = i8::try_from(m).ok()?;
        let d = i8::try_from(day).ok()?;
        Date::new(y, m, d).ok()
    };
    if let (Some(y), Some(m)) = (year, month) {
        let d = mk(y, m).ok_or_else(|| format!("invalid date {y}-{m:02}-{day:02}"))?;
        return combine(&[d], &times, ctx, &[], "", None);
    }
    if let Some(m) = month {
        // Month and day without a year: the nearest occurrence from today on.
        let y0 = ctx.today.year() as i32;
        for y in y0..y0 + 9 {
            if let Some(d) = mk(y, m)
                && d >= ctx.today
            {
                return combine(&[d], &times, ctx, &[], "", None);
            }
        }
        return Err(format!("no valid date for month={m} day={day}"));
    }
    // Day of month only ("15-го"): this month if not past, else the next month that has it.
    let (mut y, mut m) = (ctx.today.year() as i32, ctx.today.month() as i32);
    for _ in 0..14 {
        if let Some(d) = mk(y, m)
            && d >= ctx.today
        {
            return combine(&[d], &times, ctx, &[], "", None);
        }
        if m == 12 {
            y += 1;
            m = 1;
        } else {
            m += 1;
        }
    }
    Err(format!("no valid date for day={day}"))
}

fn parse_anchor(s: &str, tz: &TimeZone) -> R<Timestamp> {
    let s = s.trim();
    if let Ok(t) = s.parse::<Timestamp>() {
        return Ok(t);
    }
    if let Ok(dt) = s.parse::<DateTime>() {
        return dt
            .to_zoned_datetime(tz.clone())
            .map(|z| z.timestamp())
            .map_err(|e| e.to_string());
    }
    let d = parse_iso_date(s).map_err(|_| "anchor must be `now` or an ISO 8601 date/datetime")?;
    Ok(localize(d, Hm::new(0, 0), tz)?.0.timestamp())
}

fn resolve_relative(e: &TemporalExpr, ctx0: &Ctx) -> R<Resolution> {
    let off = e.offset.unwrap_or_default();
    if off.seconds.is_some() {
        return Err("offset does not take seconds".into());
    }
    let anchored;
    let ctx = match e.anchor.as_deref().map(str::trim) {
        None | Some("") | Some("now") => ctx0,
        Some(a) => {
            let t = parse_anchor(a, &ctx0.tz)?;
            anchored = Ctx::new(t, ctx0.tz.clone(), ctx0.prefs);
            &anchored
        }
    };
    let mut notes = Vec::new();
    let years = off.years.unwrap_or(0.0);
    let months = off.months.unwrap_or(0.0);
    let mut days_f = off.weeks.unwrap_or(0.0) * 7.0 + off.days.unwrap_or(0.0);
    let hours = off.hours.unwrap_or(0.0);
    let minutes = off.minutes.unwrap_or(0.0);
    let mut total_months = years * 12.0 + months;
    if total_months.fract() != 0.0 {
        let whole = total_months.trunc();
        days_f += ((total_months - whole) * 30.0).round();
        total_months = whole;
        notes.push("approximate".to_string());
    }
    if days_f.fract() != 0.0 {
        notes.push("approximate".to_string());
        days_f = if days_f > 0.0 {
            days_f.floor()
        } else {
            days_f.ceil()
        };
    }
    let (total_months, days_i) = (total_months as i64, days_f as i64);
    let times = time_candidates(e, ctx)?;
    let calendar_part = total_months != 0 || days_i != 0;
    let clock_part = hours != 0.0 || minutes != 0.0;
    let secs = (hours * 3600.0 + minutes * 60.0).round() as i64;
    if !calendar_part && clock_part && times.is_none() {
        // Pure elapsed time ("через 2 часа"): an exact instant, DST-safe.
        let t = ctx
            .now
            .timestamp()
            .checked_add(SignedDuration::from_secs(secs))
            .map_err(|e| e.to_string())?;
        let z = t.to_zoned_datetime(ctx.tz.clone());
        return Ok(Resolution::Point(ctx.at(z, Granularity::Datetime, notes)));
    }
    let target = add_days(add_months(ctx.today, total_months)?, days_i)?;
    if times.is_some() {
        return combine(&[target], &times, ctx, &notes, "", None);
    }
    if clock_part {
        let wall = Hm::new(ctx.now.hour(), ctx.now.minute());
        let (z, more) = localize(target, wall, &ctx.tz)?;
        let t = z
            .timestamp()
            .checked_add(SignedDuration::from_secs(secs))
            .map_err(|e| e.to_string())?;
        notes.extend(more);
        let z = t.to_zoned_datetime(ctx.tz.clone());
        return Ok(Resolution::Point(ctx.at(z, Granularity::Datetime, notes)));
    }
    Ok(Resolution::Point(ctx.day(target, notes)))
}

fn next_rule_choice() -> Option<RuleChoice> {
    Some(RuleChoice {
        key: "next-weekday".into(),
        values: vec!["nearest".into(), "next-week".into()],
    })
}

/// Pick between the nearest reading `a` and the calendar-week reading `b` by the user's rule.
fn pick_rule(a: Date, b: Date, ctx: &Ctx) -> Vec<Date> {
    if a == b {
        return vec![a];
    }
    match ctx.prefs.next_weekday_rule {
        Some(NextRule::Nearest) => vec![a],
        Some(NextRule::NextWeek) => vec![b],
        None => vec![a, b],
    }
}

fn resolve_weekday(e: &TemporalExpr, ctx: &Ctx) -> R<Resolution> {
    let wd = e.weekday.ok_or("weekday kind needs weekday")?.index();
    let which = e.which.unwrap_or(Which::Nearest);
    let times = time_candidates(e, ctx)?;
    let today = ctx.today;
    let tw = wd_index(today);
    let sow = ctx.start_of_week(today)?;
    let in_week = (wd + 7 - ctx.prefs.week_start.index()) % 7;
    if let Some(w) = e.week_offset {
        let d = add_days(sow, 7 * w + in_week as i64)?;
        return combine(&[d], &times, ctx, &[], "", None);
    }
    match which {
        Which::Nearest => {
            let delta = (wd + 7 - tw) % 7;
            if delta == 0 {
                return combine(
                    &[today, add_days(today, 7)?],
                    &times,
                    ctx,
                    &[],
                    "time.q.today_or_week",
                    None,
                );
            }
            combine(
                &[add_days(today, delta as i64)?],
                &times,
                ctx,
                &[],
                "",
                None,
            )
        }
        Which::This => {
            let d = add_days(sow, in_week as i64)?;
            if d < today {
                return combine(
                    &[d, add_days(d, 7)?],
                    &times,
                    ctx,
                    &[],
                    "time.q.passed_or_coming",
                    None,
                );
            }
            combine(&[d], &times, ctx, &[], "", None)
        }
        Which::Next => {
            let delta = match (wd + 7 - tw) % 7 {
                0 => 7,
                n => n,
            };
            let a = add_days(today, delta as i64)?;
            let b = add_days(sow, 7 + in_week as i64)?;
            let days = pick_rule(a, b, ctx);
            combine(
                &days,
                &times,
                ctx,
                &[],
                "time.q.coming_or_next_week",
                next_rule_choice(),
            )
        }
        Which::Last => {
            let delta = match (tw + 7 - wd) % 7 {
                0 => 7,
                n => n,
            };
            let a = add_days(today, -(delta as i64))?;
            let b = add_days(add_days(sow, -7)?, in_week as i64)?;
            let days = pick_rule(a, b, ctx);
            combine(
                &days,
                &times,
                ctx,
                &[],
                "time.q.recent_or_last_week",
                next_rule_choice(),
            )
        }
    }
}

fn resolve_part_of_day(e: &TemporalExpr, ctx: &Ctx) -> R<Resolution> {
    if e.part_of_day.is_none() {
        return Err("part_of_day kind needs part_of_day".into());
    }
    let times = time_candidates(e, ctx)?;
    if let Some(off) = e.day_offset {
        return combine(&[add_days(ctx.today, off)?], &times, ctx, &[], "", None);
    }
    let hm = times.as_ref().map(|t| t.list[0]).ok_or("no time")?;
    let (z, _) = localize(ctx.today, hm, &ctx.tz)?;
    if z.timestamp() > ctx.now.timestamp() {
        return combine(&[ctx.today], &times, ctx, &[], "", None);
    }
    combine(
        &[add_days(ctx.today, 1)?],
        &times,
        ctx,
        &["rolled_to_next_day".to_string()],
        "",
        None,
    )
}

fn fmt_g(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        let s = format!("{v}");
        s.trim_end_matches('0').to_string()
    }
}

fn resolve_duration(e: &TemporalExpr) -> R<Resolution> {
    let d = e.duration.unwrap_or_default();
    let years = d.years.unwrap_or(0.0);
    let months = d.months.unwrap_or(0.0);
    let days_f = d.weeks.unwrap_or(0.0) * 7.0 + d.days.unwrap_or(0.0);
    let whole_days = days_f.floor() as i64;
    let secs = ((days_f - whole_days as f64) * 86400.0
        + d.hours.unwrap_or(0.0) * 3600.0
        + d.minutes.unwrap_or(0.0) * 60.0
        + d.seconds.unwrap_or(0.0))
    .round() as i64;
    let (h, rem) = (secs / 3600, secs % 3600);
    let (m, s) = (rem / 60, rem % 60);
    let mut iso = String::from("P");
    if years != 0.0 {
        iso.push_str(&format!("{}Y", fmt_g(years)));
    }
    if months != 0.0 {
        iso.push_str(&format!("{}M", fmt_g(months)));
    }
    if whole_days != 0 {
        iso.push_str(&format!("{whole_days}D"));
    }
    if h != 0 || m != 0 || s != 0 {
        iso.push('T');
        if h != 0 {
            iso.push_str(&format!("{h}H"));
        }
        if m != 0 {
            iso.push_str(&format!("{m}M"));
        }
        if s != 0 {
            iso.push_str(&format!("{s}S"));
        }
    }
    if iso == "P" {
        iso = "PT0S".into();
    }
    let calendar = years != 0.0 || months != 0.0;
    Ok(Resolution::Duration {
        iso,
        seconds: (!calendar).then_some(whole_days * 86400 + secs),
        notes: if calendar {
            vec!["calendar_duration_length_depends_on_start".into()]
        } else {
            Vec::new()
        },
    })
}

fn period_range(period: Period, ctx: &Ctx) -> R<(Vec<(Date, Date)>, &'static str)> {
    let today = ctx.today;
    let sow = ctx.start_of_week(today)?;
    let span = |s: Date, n: i64| -> R<(Date, Date)> { Ok((s, add_days(s, n)?)) };
    Ok(match period {
        Period::ThisWeek | Period::NextWeek | Period::LastWeek => {
            let shift = match period {
                Period::NextWeek => 7,
                Period::LastWeek => -7,
                _ => 0,
            };
            (vec![span(add_days(sow, shift)?, 6)?], "")
        }
        Period::ThisWeekend | Period::NextWeekend => {
            let tw = wd_index(today);
            let sat = if tw == 6 {
                add_days(today, -1)?
            } else {
                add_days(today, ((5 + 7 - tw) % 7) as i64)?
            };
            if period == Period::ThisWeekend {
                return Ok((vec![span(sat, 1)?], ""));
            }
            if tw >= 5 {
                return Ok((vec![span(add_days(sat, 7)?, 1)?], ""));
            }
            let opts = pick_rule(sat, add_days(sat, 7)?, ctx);
            (
                opts.into_iter()
                    .map(|o| span(o, 1))
                    .collect::<R<Vec<_>>>()?,
                "time.q.weekend_or_after",
            )
        }
        Period::ThisMonth | Period::NextMonth => {
            let mut first = today.first_of_month();
            if period == Period::NextMonth {
                first = add_months(first, 1)?;
            }
            (vec![(first, first.last_of_month())], "")
        }
        Period::ThisQuarter | Period::NextQuarter => {
            let qm = (today.month() - 1) / 3 * 3 + 1;
            let mut first = Date::new(today.year(), qm, 1).map_err(|e| e.to_string())?;
            if period == Period::NextQuarter {
                first = add_months(first, 3)?;
            }
            let end = add_months(first, 2)?;
            (vec![(first, end.last_of_month())], "")
        }
        Period::ThisYear | Period::NextYear => {
            let y = today.year() + i16::from(period == Period::NextYear);
            (
                vec![(
                    Date::new(y, 1, 1).map_err(|e| e.to_string())?,
                    Date::new(y, 12, 31).map_err(|e| e.to_string())?,
                )],
                "",
            )
        }
    })
}

fn resolve_range(e: &TemporalExpr, ctx: &Ctx) -> R<Resolution> {
    if let Some(p) = e.period {
        let (opts, q) = period_range(p, ctx)?;
        let ranges: Vec<Resolution> = opts
            .into_iter()
            .map(|(s, en)| Resolution::Range {
                start: ctx.day(s, Vec::new()),
                end: ctx.day(en, Vec::new()),
            })
            .collect();
        let rule = (ranges.len() == 2).then(next_rule_choice).flatten();
        return Ok(one_or_many(ranges, q, rule));
    }
    let start_e = e.start.as_deref().ok_or("range needs period or start")?;
    let start = match resolve_one(start_e, ctx)? {
        Resolution::Point(p) => p,
        other => return Ok(other),
    };
    let end = if let Some(end_e) = e.end.as_deref() {
        let end_e = if end_e.kind.is_none() {
            TemporalExpr {
                kind: Some(Kind::Absolute),
                date: Some(DateSpec::Iso(start.when.date().to_string())),
                time: end_e.time.clone(),
                part_of_day: end_e.part_of_day,
                hour12: end_e.hour12,
                ..TemporalExpr::default()
            }
        } else {
            end_e.clone()
        };
        match resolve_one(&end_e, ctx)? {
            Resolution::Point(p) => p,
            other => return Ok(other),
        }
    } else if let Some(d) = e.duration {
        let months = (d.years.unwrap_or(0.0) * 12.0 + d.months.unwrap_or(0.0)) as i64;
        let days = (d.weeks.unwrap_or(0.0) * 7.0 + d.days.unwrap_or(0.0)) as i64;
        match &start.when {
            When::Day(s) => ctx.day(add_days(add_months(*s, months)?, days - 1)?, Vec::new()),
            When::At(z) => {
                let local = z.datetime();
                let day = add_days(add_months(local.date(), months)?, days)?;
                let (ez, _) = localize(day, Hm::new(local.hour(), local.minute()), &ctx.tz)?;
                let secs = (d.hours.unwrap_or(0.0) * 3600.0 + d.minutes.unwrap_or(0.0) * 60.0)
                    .round() as i64;
                let t = ez
                    .timestamp()
                    .checked_add(SignedDuration::from_secs(secs))
                    .map_err(|e| e.to_string())?;
                ctx.at(
                    t.to_zoned_datetime(ctx.tz.clone()),
                    Granularity::Datetime,
                    Vec::new(),
                )
            }
        }
    } else {
        return Err("range needs end or duration".into());
    };
    match (&start.when, &end.when) {
        (When::Day(a), When::Day(b)) if b < a => return Err("range end is before start".into()),
        (When::At(a), When::At(b)) if b.timestamp() <= a.timestamp() => {
            return Err("range end is not after start".into());
        }
        _ => {}
    }
    Ok(Resolution::Range { start, end })
}

struct Rule {
    freq: Freq,
    byday_idx: Vec<usize>,
    ordinal: Option<i64>,
    bymonthday: Option<i64>,
    bymonth: Option<Vec<i32>>,
}

fn matches_rule(d: Date, r: &Rule) -> bool {
    if let Some(ms) = &r.bymonth
        && !ms.contains(&(d.month() as i32))
    {
        return false;
    }
    let wd = wd_index(d);
    match r.freq {
        Freq::Daily | Freq::Weekly => r.byday_idx.contains(&wd),
        _ => {
            let last = d.days_in_month() as i64;
            let day = d.day() as i64;
            if let Some(md) = r.bymonthday {
                let target = if md > 0 { md } else { last + md + 1 };
                return day == target;
            }
            if let Some(n) = r.ordinal {
                if !r.byday_idx.contains(&wd) {
                    return false;
                }
                if n > 0 {
                    return (day - 1) / 7 + 1 == n;
                }
                return (last - day) / 7 + 1 == -n;
            }
            false
        }
    }
}

fn resolve_recurrence(e: &TemporalExpr, ctx: &Ctx) -> R<Resolution> {
    let times = time_candidates(e, ctx)?;
    if let Some(t) = &times
        && t.list.len() > 1
    {
        let mut cands = Vec::new();
        for hm in &t.list {
            let mut one = e.clone();
            one.time = Some(hm.to_string());
            one.hour12 = None;
            one.part_of_day = None;
            cands.push(resolve_recurrence(&one, ctx)?);
        }
        return Ok(one_or_many(cands, "time.q.morning_or_evening", None));
    }
    let freq = e.freq.ok_or("recurrence needs freq")?;
    let interval = e.interval.unwrap_or(1);
    if interval < 1 {
        return Err("interval must be >= 1".into());
    }
    let byday: Vec<usize> = e
        .byday
        .clone()
        .unwrap_or_default()
        .into_iter()
        .map(Wd::index)
        .collect();
    let ordinal = e.ordinal;
    let mut bymonthday = e.bymonthday;
    let mut bymonth = e.bymonth.as_ref().map(|m| m.list());
    let byday_idx = match freq {
        Freq::Daily if byday.is_empty() => (0..7).collect(),
        Freq::Weekly if byday.is_empty() => vec![wd_index(ctx.today)],
        _ => byday.clone(),
    };
    if matches!(freq, Freq::Monthly | Freq::Yearly) && bymonthday.is_none() && ordinal.is_none() {
        if !byday.is_empty() {
            return Err(
                "monthly/yearly byday needs ordinal (e.g. 2 for the second, -1 for the last)"
                    .into(),
            );
        }
        bymonthday = Some(ctx.today.day() as i64);
    }
    if freq == Freq::Yearly && bymonth.as_ref().is_none_or(|m| m.is_empty()) {
        bymonth = Some(vec![ctx.today.month() as i32]);
    }
    if ordinal.is_some() && byday.len() != 1 {
        return Err("ordinal needs exactly one byday".into());
    }
    let mut parts = vec![format!(
        "FREQ={}",
        match freq {
            Freq::Daily => "DAILY",
            Freq::Weekly => "WEEKLY",
            Freq::Monthly => "MONTHLY",
            Freq::Yearly => "YEARLY",
        }
    )];
    if interval != 1 {
        parts.push(format!("INTERVAL={interval}"));
    }
    if let Some(c) = e.count {
        parts.push(format!("COUNT={c}"));
    }
    if let Some(u) = &e.until {
        parts.push(format!("UNTIL={}", u.replace('-', "")));
    }
    if let Some(ms) = &bymonth
        && (freq == Freq::Yearly || e.bymonth.is_some())
    {
        parts.push(format!(
            "BYMONTH={}",
            ms.iter()
                .map(|m| m.to_string())
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
    if matches!(freq, Freq::Monthly | Freq::Yearly)
        && let Some(md) = bymonthday
    {
        parts.push(format!("BYMONTHDAY={md}"));
    }
    if let Some(n) = ordinal {
        parts.push(format!("BYDAY={n}{}", cal::RRULE_DAYS[byday[0]]));
    } else if !byday.is_empty() || freq == Freq::Weekly {
        let mut idx = byday_idx.clone();
        idx.sort();
        parts.push(format!(
            "BYDAY={}",
            idx.iter()
                .map(|i| cal::RRULE_DAYS[*i])
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
    let time = times.as_ref().map(|t| t.list[0]);
    if let Some(t) = time {
        parts.push(format!("BYHOUR={}", t.h));
        parts.push(format!("BYMINUTE={}", t.m));
    }
    let rrule = parts.join(";");
    let rule = Rule {
        freq,
        byday_idx,
        ordinal,
        bymonthday,
        bymonth,
    };
    let until = match &e.until {
        Some(u) => Some(parse_iso_date(u)?),
        None => None,
    };
    let limit = e.count.unwrap_or(3).clamp(1, 3) as usize;
    let mut occ: Vec<Point> = Vec::new();
    let mut anchor: Option<Date> = None;
    let mut d = ctx.today;
    for _ in 0..366 * 9 {
        if until.is_some_and(|u| d > u) {
            break;
        }
        if matches_rule(d, &rule) {
            let point = match (time, &times) {
                (Some(t), Some(ts)) => {
                    let (z, n) = localize(d, t, &ctx.tz)?;
                    (z.timestamp() >= ctx.now.timestamp()).then(|| ctx.at(z, ts.gran(), n))
                }
                _ => Some(ctx.day(d, Vec::new())),
            };
            if let Some(p) = point {
                let aligned = match (anchor, interval > 1) {
                    (Some(a), true) => match freq {
                        Freq::Daily => cal::days_between(a, d) % interval == 0,
                        Freq::Weekly => {
                            let wa = ctx.start_of_week(a)?;
                            let wd = ctx.start_of_week(d)?;
                            (cal::days_between(wa, wd) / 7) % interval == 0
                        }
                        Freq::Monthly => {
                            let n = (d.year() as i64 - a.year() as i64) * 12 + d.month() as i64
                                - a.month() as i64;
                            n % interval == 0
                        }
                        Freq::Yearly => (d.year() as i64 - a.year() as i64) % interval == 0,
                    },
                    _ => true,
                };
                if aligned {
                    anchor.get_or_insert(d);
                    occ.push(p);
                    if occ.len() >= limit {
                        break;
                    }
                }
            }
        }
        d = add_days(d, 1)?;
    }
    if occ.is_empty() {
        return Err("recurrence has no occurrences".into());
    }
    let mut first = occ[0].clone();
    first.floating = true;
    Ok(Resolution::Recurrence {
        rrule,
        first,
        next: occ,
        tz: ctx.tz_name.clone(),
    })
}

fn resolve_vague_deadline(e: &TemporalExpr, ctx: &Ctx) -> R<Resolution> {
    let kind = e.deadline.ok_or("vague_deadline needs deadline")?;
    let which = e.which.unwrap_or(Which::This);
    let step = match which {
        Which::This => 0,
        Which::Next => 1,
        _ => return Err("vague_deadline which must be this|next".into()),
    };
    let today = ctx.today;
    let end_for = |shift: i64| -> R<Date> {
        match kind {
            Deadline::EndOfDay => add_days(today, shift),
            Deadline::EndOfWeek => {
                let eow =
                    (ctx.prefs.end_of_week_day.index() + 7 - ctx.prefs.week_start.index()) % 7;
                add_days(ctx.start_of_week(today)?, 7 * shift + eow as i64)
            }
            Deadline::EndOfMonth => {
                let first = add_months(today.first_of_month(), shift)?;
                Ok(first.last_of_month())
            }
            Deadline::EndOfQuarter => {
                let qm = (today.month() - 1) / 3 * 3 + 3;
                let last = add_months(
                    Date::new(today.year(), qm, 1).map_err(|e| e.to_string())?,
                    3 * shift,
                )?;
                last_of_month(last.year(), last.month())
            }
            Deadline::EndOfYear => {
                Date::new(today.year() + shift as i16, 12, 31).map_err(|e| e.to_string())
            }
        }
    };
    let t = match &e.time {
        Some(t) => Hm::parse(t)?,
        None => ctx.prefs.deadline_time,
    };
    let (mut z, mut notes) = localize(end_for(step)?, t, &ctx.tz)?;
    if z.timestamp() < ctx.now.timestamp() && which == Which::This {
        let (z2, n2) = localize(end_for(1)?, t, &ctx.tz)?;
        z = z2;
        notes = n2;
        notes.push("rolled_over_to_next_period".into());
    }
    Ok(Resolution::Point(ctx.at(z, Granularity::Datetime, notes)))
}

fn resolve_one(e: &TemporalExpr, ctx: &Ctx) -> R<Resolution> {
    let kind = e.kind.ok_or("expression needs a kind")?;
    let other;
    let local = match e.tz.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        Some(name) if name != ctx.tz_name => {
            let tz = TimeZone::get(name).map_err(|_| format!("unknown time zone `{name}`"))?;
            other = Ctx::new(ctx.now.timestamp(), tz, ctx.prefs);
            &other
        }
        _ => ctx,
    };
    let mut r = match kind {
        Kind::Absolute => resolve_absolute(e, local),
        Kind::Relative => resolve_relative(e, local),
        Kind::Weekday => resolve_weekday(e, local),
        Kind::PartOfDay => resolve_part_of_day(e, local),
        Kind::Duration => resolve_duration(e),
        Kind::Range => resolve_range(e, local),
        Kind::Recurrence => resolve_recurrence(e, local),
        Kind::VagueDeadline => resolve_vague_deadline(e, local),
    }?;
    if !std::ptr::eq(local, ctx)
        && let Resolution::Point(p) = &mut r
        && let When::At(z) = &p.when
    {
        p.user_value = Some(z.timestamp().to_zoned_datetime(ctx.tz.clone()));
    }
    Ok(r)
}

/// Resolve one expression at `now` in the user's zone `tz`.
pub fn resolve(
    expr: &TemporalExpr,
    now: Timestamp,
    tz: &TimeZone,
    prefs: &Prefs,
) -> Result<Resolution, String> {
    let ctx = Ctx::new(now, tz.clone(), prefs);
    resolve_one(expr, &ctx)
}

/// `instant + amounts` in `tz`: calendar units (years, months, weeks, days) move the wall
/// clock, hours/minutes/seconds are elapsed time (spec: temporal, "Time tools").
pub fn add(at: &ZonedDateTime, a: &Amounts, sign: i64) -> Result<ZonedDateTime, String> {
    let months = ((a.years.unwrap_or(0.0) * 12.0 + a.months.unwrap_or(0.0)) * sign as f64) as i64;
    let days_f = (a.weeks.unwrap_or(0.0) * 7.0 + a.days.unwrap_or(0.0)) * sign as f64;
    let days = days_f.trunc() as i64;
    let secs = ((days_f.fract()) * 86400.0
        + (a.hours.unwrap_or(0.0) * 3600.0
            + a.minutes.unwrap_or(0.0) * 60.0
            + a.seconds.unwrap_or(0.0))
            * sign as f64)
        .round() as i64;
    let tz = at.time_zone().clone();
    let local = at.datetime();
    let day = add_days(add_months(local.date(), months)?, days)?;
    let dt = DateTime::new(
        day.year(),
        day.month(),
        day.day(),
        local.hour(),
        local.minute(),
        local.second(),
        0,
    )
    .map_err(|e| e.to_string())?;
    let z = tz
        .to_ambiguous_zoned_datetime(dt)
        .compatible()
        .map_err(|e| e.to_string())?;
    let t = z
        .timestamp()
        .checked_add(SignedDuration::from_secs(secs))
        .map_err(|e| e.to_string())?;
    Ok(t.to_zoned_datetime(tz))
}

/// Days until a date (negative when past).
pub fn days_until(from: Date, to: Date) -> i64 {
    cal::days_between(from, to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn at(now: &str, tz: &str, e: serde_json::Value) -> Resolution {
        at_prefs(now, tz, e, &Prefs::default())
    }

    fn at_prefs(now: &str, tz: &str, e: serde_json::Value, p: &Prefs) -> Resolution {
        let e = TemporalExpr::from_json(&e).unwrap();
        resolve(&e, now.parse().unwrap(), &TimeZone::get(tz).unwrap(), p).unwrap()
    }

    fn value(r: &Resolution) -> String {
        r.primary().unwrap_or_else(|| panic!("ambiguous: {r:?}"))
    }

    fn values(r: &Resolution) -> Vec<String> {
        match r {
            Resolution::Ambiguous { candidates, .. } => {
                candidates.iter().filter_map(|c| c.primary()).collect()
            }
            other => panic!("not ambiguous: {other:?}"),
        }
    }

    const NOW: &str = "2026-12-01T09:48:00+03:00";
    const MSK: &str = "Europe/Moscow";

    #[test]
    fn ambiguity_questions_in_both_languages() {
        // localization "Clarify questions in the UI language"
        let r = at(
            NOW,
            MSK,
            json!({"kind": "weekday", "weekday": "thu", "which": "next"}),
        );
        assert_eq!(
            r.question(Lang::Ru).as_deref(),
            Some("Ближайший или тот, что на следующей календарной неделе?")
        );
        assert_eq!(
            r.question(Lang::En).as_deref(),
            Some("This coming one or the one in next calendar week?")
        );
        assert_eq!(
            r.to_json(Lang::Ru)["question"],
            r.question(Lang::Ru).unwrap()
        );
        let r = at(NOW, MSK, json!({"kind": "weekday", "weekday": "tue"}));
        assert_eq!(
            r.question(Lang::Ru).as_deref(),
            Some("Сегодня или через неделю?")
        );
        assert_eq!(
            r.to_json(Lang::En)["question"],
            "Today or a week from today?"
        );
        assert!(
            at(NOW, MSK, json!({"kind": "relative", "offset": {"days": 1}}))
                .question(Lang::Ru)
                .is_none()
        );
    }

    #[test]
    fn dst_change() {
        // spec scenario "DST change": "завтра в 9 утра" at 2026-03-28T12:00 Europe/Berlin
        let r = at(
            "2026-03-28T12:00:00+01:00",
            "Europe/Berlin",
            json!({"kind": "relative", "offset": {"days": 1}, "time": "09:00", "part_of_day": "morning"}),
        );
        assert_eq!(value(&r), "2026-03-29T09:00:00+02:00");
        // elapsed time across the switch moves the wall clock by 13 h
        let r = at(
            "2027-03-27T20:00:00+01:00",
            "Europe/Berlin",
            json!({"kind": "relative", "offset": {"hours": 12}}),
        );
        assert_eq!(value(&r), "2027-03-28T09:00:00+02:00");
        // a time inside the gap moves forward, a repeated one takes the first occurrence
        let r = at(
            NOW,
            "Europe/Berlin",
            json!({"kind": "absolute", "date": "2027-03-28", "time": "02:30"}),
        );
        assert_eq!(value(&r), "2027-03-28T03:30:00+02:00");
        let r = at(
            NOW,
            "Europe/Berlin",
            json!({"kind": "absolute", "date": "2027-10-31", "time": "02:30"}),
        );
        assert_eq!(value(&r), "2027-10-31T02:30:00+02:00");
    }

    #[test]
    fn month_end() {
        // spec scenario "Month end": "через месяц" at 2026-01-31 Europe/Moscow
        let r = at(
            "2026-01-31T12:00:00+03:00",
            MSK,
            json!({"kind": "relative", "offset": {"months": 1}}),
        );
        assert_eq!(value(&r), "2026-02-28");
        let r = at(
            "2028-01-31T12:00:00+03:00",
            MSK,
            json!({"kind": "relative", "offset": {"months": 1}}),
        );
        assert_eq!(value(&r), "2028-02-29");
    }

    #[test]
    fn recurrence() {
        // spec scenario "Recurrence": "каждый второй вторник месяца в 10:00"
        let r = at(
            NOW,
            MSK,
            json!({"kind": "recurrence", "freq": "monthly", "byday": ["tue"], "ordinal": 2, "time": "10:00"}),
        );
        let Resolution::Recurrence {
            rrule, first, next, ..
        } = &r
        else {
            panic!("{r:?}")
        };
        assert_eq!(rrule, "FREQ=MONTHLY;BYDAY=2TU;BYHOUR=10;BYMINUTE=0");
        assert_eq!(first.value(), "2026-12-08T10:00:00+03:00");
        assert_eq!(next[1].value(), "2027-01-12T10:00:00+03:00");
        let r = at(
            NOW,
            MSK,
            json!({"kind": "recurrence", "freq": "weekly", "interval": 2, "byday": ["tue"]}),
        );
        let Resolution::Recurrence { rrule, next, .. } = &r else {
            panic!()
        };
        assert_eq!(rrule, "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU");
        assert_eq!(next[1].value(), "2026-12-15");
        let r = at(
            NOW,
            MSK,
            json!({"kind": "recurrence", "freq": "monthly", "byday": ["fri"], "ordinal": -1}),
        );
        assert_eq!(value(&r), "2026-12-25");
    }

    #[test]
    fn weekday_with_part_of_day_and_rules() {
        let e = json!({"kind": "weekday", "weekday": "thu", "which": "next", "part_of_day": "afternoon"});
        let r = at(NOW, MSK, e.clone());
        assert_eq!(
            values(&r),
            ["2026-12-03T14:00:00+03:00", "2026-12-10T14:00:00+03:00"]
        );
        let Resolution::Ambiguous {
            rule: Some(rule), ..
        } = &r
        else {
            panic!()
        };
        assert_eq!(rule.key, "next-weekday");
        let p = Prefs {
            next_weekday_rule: Some(NextRule::NextWeek),
            ..Prefs::default()
        };
        assert_eq!(
            value(&at_prefs(NOW, MSK, e, &p)),
            "2026-12-10T14:00:00+03:00"
        );
        let r = at(NOW, MSK, json!({"kind": "weekday", "weekday": "tue"}));
        assert_eq!(values(&r), ["2026-12-01", "2026-12-08"]);
        let r = at(
            NOW,
            MSK,
            json!({"kind": "weekday", "weekday": "mon", "which": "next"}),
        );
        assert_eq!(value(&r), "2026-12-07");
    }

    #[test]
    fn clock_readings() {
        let r = at(
            NOW,
            MSK,
            json!({"kind": "absolute", "time": "08:00", "hour12": true}),
        );
        assert_eq!(
            values(&r),
            ["2026-12-01T20:00:00+03:00", "2026-12-02T08:00:00+03:00"]
        );
        let r = at(
            NOW,
            MSK,
            json!({"kind": "absolute", "time": "03:00", "hour12": true}),
        );
        assert_eq!(value(&r), "2026-12-01T15:00:00+03:00");
        let r = at(
            NOW,
            MSK,
            json!({"kind": "part_of_day", "part_of_day": "morning"}),
        );
        assert_eq!(value(&r), "2026-12-02T09:00:00+03:00");
        let Resolution::Point(p) = r else { panic!() };
        assert_eq!(p.granularity, Granularity::PartOfDay);
    }

    #[test]
    fn deadlines_periods_durations() {
        let r = at(
            NOW,
            MSK,
            json!({"kind": "vague_deadline", "deadline": "end_of_quarter"}),
        );
        assert_eq!(value(&r), "2026-12-31T18:00:00+03:00");
        let r = at(
            "2026-12-31T10:00:00+03:00",
            MSK,
            json!({"kind": "vague_deadline", "deadline": "end_of_week"}),
        );
        assert_eq!(value(&r), "2027-01-01T18:00:00+03:00");
        let r = at(NOW, MSK, json!({"kind": "range", "period": "this_weekend"}));
        assert_eq!(value(&r), "2026-12-05");
        let r = at(
            NOW,
            MSK,
            json!({"kind": "duration", "duration": {"hours": 1.5}}),
        );
        assert_eq!(value(&r), "PT1H30M");
        let r = at(
            NOW,
            MSK,
            json!({"kind": "relative", "offset": {"weeks": 1.5}}),
        );
        assert_eq!(value(&r), "2026-12-11");
    }

    #[test]
    fn other_zone_and_anchor() {
        let r = at(
            NOW,
            MSK,
            json!({"kind": "absolute", "time": "15:00", "tz": "Europe/Berlin"}),
        );
        let Resolution::Point(p) = &r else { panic!() };
        assert_eq!(p.value(), "2026-12-01T15:00:00+01:00");
        assert_eq!(
            iso(p.user_value.as_ref().unwrap()),
            "2026-12-01T17:00:00+03:00"
        );
        let r = at(
            NOW,
            MSK,
            json!({"kind": "relative", "offset": {"weeks": 1}, "anchor": "2026-12-10"}),
        );
        assert_eq!(value(&r), "2026-12-17");
    }

    #[test]
    fn add_keeps_wall_clock() {
        let z: ZonedDateTime = "2026-12-01T10:00:00+03:00[Europe/Moscow]".parse().unwrap();
        let r = add(
            &z,
            &Amounts {
                days: Some(10.0),
                ..Amounts::default()
            },
            1,
        )
        .unwrap();
        assert_eq!(iso(&r), "2026-12-11T10:00:00+03:00");
    }
}
