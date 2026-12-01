//! Time tools (spec: temporal, "Time tools"): `time_resolve`, `time_add`, `time_diff`,
//! `time_calendar`, all risk `read`. Dates are computed here, never by the model.

use std::sync::Arc;

use futures::future::BoxFuture;
use jiff::ZonedDateTime;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use lh_proto::Risk;
use lh_time::Lang;
use lh_time::expr::Amounts;
use lh_time::resolve::iso;
use serde_json::{Value, json};

use super::{Registry, Tool, ToolCtx};
use crate::temporal::{Resolved, TimeCtx, resolved_json};

/// Add the four time tools.
pub fn register(r: Registry, time: Arc<TimeCtx>) -> Registry {
    r.with(Arc::new(TimeResolve(time.clone())))
        .with(Arc::new(TimeAdd(time.clone())))
        .with(Arc::new(TimeDiff(time.clone())))
        .with(Arc::new(TimeCalendar(time)))
}

fn zone_arg(t: &TimeCtx, args: &Value) -> Result<TimeZone, String> {
    match args.get("tz").and_then(Value::as_str).map(str::trim) {
        Some(n) if !n.is_empty() => TimeZone::get(n).map_err(|e| {
            format!("unknown time zone `{n}` (expected an IANA name such as Europe/Moscow): {e}")
        }),
        _ => Ok(t.zone()),
    }
}

/// An instant: RFC 3339 with offset, a civil date-time or date in `tz`, or `now`.
fn instant_arg(t: &TimeCtx, v: Option<&Value>, tz: &TimeZone) -> Result<ZonedDateTime, String> {
    let s = v.and_then(Value::as_str).map(str::trim).unwrap_or("now");
    if s.is_empty() || s == "now" {
        return Ok(t.now().timestamp().to_zoned_datetime(tz.clone()));
    }
    if let Ok(ts) = s.parse::<jiff::Timestamp>() {
        return Ok(ts.to_zoned_datetime(tz.clone()));
    }
    if let Ok(dt) = s.parse::<jiff::civil::DateTime>() {
        return dt
            .to_zoned_datetime(tz.clone())
            .map_err(|e| e.to_string());
    }
    if let Ok(d) = s.parse::<Date>() {
        return d
            .to_zoned_datetime(tz.clone())
            .map_err(|e| e.to_string());
    }
    Err(format!(
        "bad instant `{s}`: expected RFC 3339 (2026-12-01T10:00:00+03:00), a date (2026-12-01) or `now`"
    ))
}

fn amounts_arg(args: &Value) -> Amounts {
    let f = |k: &str| args.get(k).and_then(Value::as_f64);
    Amounts {
        years: f("years"),
        months: f("months"),
        weeks: f("weeks"),
        days: f("days"),
        hours: f("hours"),
        minutes: f("minutes"),
        seconds: None,
    }
}

fn lang_arg(args: &Value) -> Lang {
    match args.get("lang").and_then(Value::as_str) {
        Some("en") => Lang::En,
        _ => Lang::Ru,
    }
}

fn point(z: &ZonedDateTime, lang: Lang) -> Value {
    let wd = lh_time::cal::wd_index(z.date());
    json!({
        "iso": iso(z),
        "weekday": lh_time::cal::EN_WD[wd],
        "weekday_local": lh_time::cal::wd_name(wd, lang),
        "tz": z.time_zone().iana_name().unwrap_or("UTC"),
    })
}

/// `time_resolve {text?, expr?}`.
pub struct TimeResolve(Arc<TimeCtx>);

impl Tool for TimeResolve {
    fn name(&self) -> &str {
        "time_resolve"
    }

    fn description(&self) -> &str {
        "Turn a date/time phrase from the user's words into exact values, computed by code: \"в следующий четверг после обеда\", \"через полторы недели\", \"каждый второй вторник месяца в 10\", \"by the end of the quarter\". Call it for every date or time the user mentions instead of computing dates yourself. Pass the phrase as `text` (the rules handle common Russian and English forms; other spans go to an extraction model), or a structured `expr` you extracted. Returns {now, tz, results: [{value | start/end | rrule | ambiguous: [...candidates], question, weekday, display, ...}]}. When a result is ambiguous, ask the user (see its `instruction`)."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "text": {"type": "string", "description": "The phrase as the user said it."},
                "expr": {"type": "object", "description": "A TemporalExpr: {kind: absolute|relative|weekday|part_of_day|duration|range|recurrence|vague_deadline, ...}; relative kinds never carry a computed date."},
                "lang": {"type": "string", "enum": ["ru", "en"], "description": "Language of display strings (default ru)."}
            },
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let t = &self.0;
            let now = t.now();
            let lang = match args.get("lang").and_then(Value::as_str) {
                Some(_) => lang_arg(&args),
                None => args
                    .get("text")
                    .and_then(Value::as_str)
                    .map(Lang::detect)
                    .unwrap_or(Lang::Ru),
            };
            let items = if let Some(e) = args.get("expr").filter(|v| !v.is_null()) {
                let expr = lh_time::TemporalExpr::from_json(e)?;
                let prefs = t.prefs().await;
                vec![Resolved {
                    text: expr.raw_span.clone().unwrap_or_default(),
                    result: lh_time::resolve(&expr, now.timestamp(), &t.zone(), &prefs),
                    expr,
                    source: "expr",
                }]
            } else {
                let text = args
                    .get("text")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or("pass `text` (the phrase) or `expr`")?;
                t.resolve_text(text).await?
            };
            if items.is_empty() {
                return Err("no date or time found in the text".into());
            }
            Ok(resolved_json(&items, &now, lang).to_string())
        })
    }
}

/// `time_add {at?, years?, months?, weeks?, days?, hours?, minutes?, subtract?, tz?}`.
pub struct TimeAdd(Arc<TimeCtx>);

impl Tool for TimeAdd {
    fn name(&self) -> &str {
        "time_add"
    }

    fn description(&self) -> &str {
        "Add (or subtract) a duration to an instant in a time zone. Calendar units (years, months, weeks, days) keep the wall-clock time across DST; hours and minutes are elapsed time. Months clamp to the month end (31 Jan + 1 month = 28/29 Feb). Returns {iso, weekday, weekday_local, tz}."
    }

    fn parameters(&self) -> Value {
        let n = json!({"type": "number"});
        json!({
            "type": "object",
            "properties": {
                "at": {"type": "string", "description": "RFC 3339 instant (2026-12-01T10:00:00+03:00), a date, or `now` (default)."},
                "years": n, "months": n, "weeks": n, "days": n, "hours": n, "minutes": n,
                "subtract": {"type": "boolean", "description": "Subtract instead of add."},
                "tz": {"type": "string", "description": "IANA zone of the result (default: the user's zone)."},
                "lang": {"type": "string", "enum": ["ru", "en"]}
            },
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let tz = zone_arg(&self.0, &args)?;
            let at = instant_arg(&self.0, args.get("at"), &tz)?;
            let sign = if args.get("subtract").and_then(Value::as_bool) == Some(true) {
                -1
            } else {
                1
            };
            let z = lh_time::resolve::add(&at, &amounts_arg(&args), sign)?;
            Ok(point(&z, lang_arg(&args)).to_string())
        })
    }
}

/// `time_diff {from, to?, tz?}`.
pub struct TimeDiff(Arc<TimeCtx>);

impl Tool for TimeDiff {
    fn name(&self) -> &str {
        "time_diff"
    }

    fn description(&self) -> &str {
        "Time between two instants: exact hours and minutes, and calendar days between their dates in a zone (\"how many days until …\"). Returns {calendar_days, hours, minutes, from, to}."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "from": {"type": "string", "description": "RFC 3339 instant, a date, or `now`."},
                "to": {"type": "string", "description": "RFC 3339 instant, a date, or `now` (default)."},
                "tz": {"type": "string", "description": "IANA zone for calendar days (default: the user's zone)."}
            },
            "required": ["from"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let tz = zone_arg(&self.0, &args)?;
            let a = instant_arg(&self.0, args.get("from"), &tz)?;
            let b = instant_arg(&self.0, args.get("to"), &tz)?;
            let secs = b.timestamp().as_second() - a.timestamp().as_second();
            let days = lh_time::resolve::days_until(a.date(), b.date());
            Ok(json!({
                "from": iso(&a),
                "to": iso(&b),
                "calendar_days": days,
                "hours": (secs as f64 / 3600.0 * 100.0).round() / 100.0,
                "minutes": secs / 60,
            })
            .to_string())
        })
    }
}

/// Longest calendar a call may ask for.
const MAX_CALENDAR_DAYS: i64 = 366;

/// `time_calendar {start?, end?, days?, tz?}`.
pub struct TimeCalendar(Arc<TimeCtx>);

impl Tool for TimeCalendar {
    fn name(&self) -> &str {
        "time_calendar"
    }

    fn description(&self) -> &str {
        "Dates with their weekdays for a range (default: 21 days from the start of the current week). Use it to check which weekday a date is, or to list days. Returns {days: [\"2026-12-01 Tuesday\", ...]}."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "start": {"type": "string", "description": "First date YYYY-MM-DD (default: the start of this week)."},
                "end": {"type": "string", "description": "Last date YYYY-MM-DD (inclusive)."},
                "days": {"type": "integer", "minimum": 1, "maximum": MAX_CALENDAR_DAYS, "description": "Number of days when `end` is not given (default 21)."},
                "tz": {"type": "string"},
                "lang": {"type": "string", "enum": ["ru", "en"]}
            },
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let t = &self.0;
            let tz = zone_arg(t, &args)?;
            let today = t.now().timestamp().to_zoned_datetime(tz).date();
            let parse = |k: &str| -> Result<Option<Date>, String> {
                match args.get(k).and_then(Value::as_str) {
                    None => Ok(None),
                    Some(s) => s
                        .trim()
                        .parse::<Date>()
                        .map(Some)
                        .map_err(|_| format!("bad `{k}` `{s}`, expected YYYY-MM-DD")),
                }
            };
            let start = match parse("start")? {
                Some(d) => d,
                None => {
                    let ws = t.prefs().await.week_start.index();
                    let back = (lh_time::cal::wd_index(today) + 7 - ws) % 7;
                    lh_time::cal::add_days(today, -(back as i64))?
                }
            };
            let n = match parse("end")? {
                Some(end) => lh_time::cal::days_between(start, end) + 1,
                None => args.get("days").and_then(Value::as_i64).unwrap_or(21),
            };
            if !(1..=MAX_CALENDAR_DAYS).contains(&n) {
                return Err(format!(
                    "the range has {n} days; it must be 1..{MAX_CALENDAR_DAYS}"
                ));
            }
            let lang = lang_arg(&args);
            let days: Vec<String> = lh_time::context::calendar(start, n as usize)
                .into_iter()
                .map(|(d, w)| {
                    let mark = if d == today { " (today)" } else { "" };
                    format!("{d} {}{mark}", lh_time::cal::wd_name(w, lang))
                })
                .collect();
            Ok(json!({"days": days}).to_string())
        })
    }
}
