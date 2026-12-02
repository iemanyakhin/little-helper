//! Model fallback for spans the rules do not cover (spec: temporal, "Rules before the model";
//! design §3): the request is a strict structured-output schema of one expression, so the model
//! extracts structure and never computes a date. The caller sends it and resolves the answer.

use std::time::Duration;

use jiff::ZonedDateTime;
use serde_json::{Value, json};

use crate::expr::TemporalExpr;
use crate::parse::parse_rules;
use crate::prefs::Prefs;
use crate::resolve::{Resolution, resolve};

/// Generation bounds of an extraction request (add-generation-limits; ADR 0003): deterministic
/// output, room for one strict-schema answer (~180–240 tokens), and a deadline after which the
/// span counts as unresolved instead of hanging a background job.
pub const TEMPERATURE: f64 = 0.0;
pub const MAX_TOKENS: u32 = 300;
pub const DEADLINE: Duration = Duration::from_secs(30);

/// System prompt of the extraction call: what each `kind` needs, how to read time of day and
/// known events, and few-shot examples (tune-temporal-fallback). The examples are deliberately
/// not phrases of the evaluation set.
pub const SYSTEM: &str = r#"You turn one span of user text into one JSON temporal expression. Code computes the date from your JSON: never compute a date yourself, describe what was said.

Pick `kind` and fill only its fields:
- weekday: a named day of the week ("в пятницу", "on Friday"), also with a time of day. Set `weekday`. `which` = null for a plain weekday, "next" only for "следующий/next", "this" for "этот/this", "last" for a past one. Do not set `offset` or `day_offset`.
- relative: an offset from now ("завтра" = offset.days 1, "через 2 часа" = offset.hours 2, "через неделю" = offset.weeks 1) or from a known event (then `anchor` is set, see below). A clock time or part of day goes to `time`/`part_of_day`, never into `offset`.
- absolute: a calendar date said as a date: `date` with year/month/day as said (year null when not said).
- part_of_day: only a part of day, today ("вечером").
- duration: a length without a moment ("на два часа"): `duration`.
- range, recurrence, vague_deadline: a named period (`period`), a repetition (`freq`, `interval`, `byday`), "by the end of the week" (`deadline`).
Set every other field to null; inside offset/duration set the unused units to null.

Time of day goes on the same expression, never as a separate one: `time` = "HH:MM" when a clock time was said (set `hour12` when it was said without morning/evening/am/pm), otherwise `part_of_day`: morning, noon, afternoon, evening, night. Lunch, обед, обеденный перерыв = noon; first thing, с утра, утречком = morning; под вечер, вечерком = evening. End of business, конец рабочего дня = `time` at the end of the working hours in the Now line. Russian: "полдевятого" = 08:30, "без четверти три" = 02:45, "часиков в десять" = 10:00 with hour12.

Approximate phrasing means the same as the exact one: "часа через два" = offset.hours 2, "денька через три" = offset.days 3.

Known events: when the span is relative to an event from Known facts (release, birthday, vacation, deadline), use kind relative, `anchor` = the date in that fact's [date: ...], copied exactly, and `offset` counted from the event (before it = negative). Never count from now in that case. Otherwise `anchor` is null: never put today's or another computed date there.

Set kind to null when the span holds no date or time.

Examples (fields not shown are null):
- "в среду утречком" -> {"kind": "weekday", "weekday": "wed", "part_of_day": "morning"}
- "минут через сорок" -> {"kind": "relative", "offset": {"minutes": 40}}
- "the morning after tomorrow" -> {"kind": "relative", "offset": {"days": 2}, "part_of_day": "morning"}
- "2 марта в три часа дня" -> {"kind": "absolute", "date": {"year": null, "month": 3, "day": 2}, "time": "15:00"}
- "за неделю до отпуска" with the fact "Отпуск с 15 января [date: 2027-01-15]" -> {"kind": "relative", "offset": {"weeks": -1}, "anchor": "2027-01-15"}
- "two days after the exam" with the fact "The exam is on March 3 [date: 2027-03-03]" -> {"kind": "relative", "offset": {"days": 2}, "anchor": "2027-03-03"}"#;

fn nullable(t: &str) -> Value {
    json!({"type": [t, "null"]})
}

fn nullable_enum(values: &[&str]) -> Value {
    let mut v: Vec<Value> = values.iter().map(|s| json!(s)).collect();
    v.push(Value::Null);
    json!({"type": ["string", "null"], "enum": v})
}

fn amounts() -> Value {
    let props: serde_json::Map<String, Value> =
        ["years", "months", "weeks", "days", "hours", "minutes"]
            .iter()
            .map(|k| (k.to_string(), nullable("number")))
            .collect();
    json!({
        "type": ["object", "null"],
        "properties": props,
        "required": ["years", "months", "weeks", "days", "hours", "minutes"],
        "additionalProperties": false
    })
}

const WD: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// Strict JSON schema of one flat expression: every field required and nullable, no extra
/// properties (OpenAI strict mode). Ranges are limited to named periods and a start + duration
/// is not expressible here; the rules cover those.
pub fn schema() -> Value {
    let fields: Vec<(&str, Value)> = vec![
        (
            "kind",
            nullable_enum(&[
                "absolute",
                "relative",
                "weekday",
                "part_of_day",
                "duration",
                "range",
                "recurrence",
                "vague_deadline",
            ]),
        ),
        ("raw_span", nullable("string")),
        ("tz", nullable("string")),
        ("time", nullable("string")),
        ("hour12", nullable("boolean")),
        (
            "part_of_day",
            nullable_enum(&["morning", "noon", "afternoon", "evening", "night"]),
        ),
        (
            "date",
            json!({
                "type": ["object", "null"],
                "properties": {"year": nullable("integer"), "month": nullable("integer"), "day": nullable("integer")},
                "required": ["year", "month", "day"],
                "additionalProperties": false
            }),
        ),
        ("offset", amounts()),
        ("anchor", nullable("string")),
        ("weekday", nullable_enum(&WD)),
        ("which", nullable_enum(&["this", "next", "nearest", "last"])),
        ("week_offset", nullable("integer")),
        ("day_offset", nullable("integer")),
        ("duration", amounts()),
        (
            "period",
            nullable_enum(&[
                "this_week",
                "next_week",
                "last_week",
                "this_weekend",
                "next_weekend",
                "this_month",
                "next_month",
                "this_quarter",
                "next_quarter",
                "this_year",
                "next_year",
            ]),
        ),
        (
            "freq",
            nullable_enum(&["daily", "weekly", "monthly", "yearly"]),
        ),
        ("interval", nullable("integer")),
        (
            "byday",
            json!({"type": ["array", "null"], "items": {"type": "string", "enum": WD}}),
        ),
        ("ordinal", nullable("integer")),
        ("bymonthday", nullable("integer")),
        (
            "deadline",
            nullable_enum(&[
                "end_of_day",
                "end_of_week",
                "end_of_month",
                "end_of_quarter",
                "end_of_year",
            ]),
        ),
    ];
    let required: Vec<&str> = fields.iter().map(|(k, _)| *k).collect();
    let props: serde_json::Map<String, Value> = fields
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
    json!({
        "type": "object",
        "properties": props,
        "required": required,
        "additionalProperties": false
    })
}

/// Known facts with the dates in them resolved by code: `"День рождения мамы — 20 декабря"` →
/// `"День рождения мамы — 20 декабря [date: 2026-12-20]"`, so the model copies an exact
/// `anchor` instead of computing one (a date without a year is its next occurrence). Facts
/// without a date the rules can read stay as they are.
pub fn annotate_facts(facts: &[String], now: &ZonedDateTime, prefs: &Prefs) -> Vec<String> {
    facts
        .iter()
        .map(|f| {
            let dates: Vec<String> = parse_rules(f)
                .found
                .iter()
                .filter_map(|x| {
                    match resolve(&x.expr, now.timestamp(), now.time_zone(), prefs).ok()? {
                        Resolution::Point(p) => Some(p.when.date().to_string()),
                        Resolution::Range { start, .. } => Some(start.when.date().to_string()),
                        _ => None,
                    }
                })
                .collect();
            if dates.is_empty() {
                f.clone()
            } else {
                format!("{f} [date: {}]", dates.join(", "))
            }
        })
        .collect()
}

/// The user message: context line, known facts (never private ones; the caller filters and
/// annotates them with [`annotate_facts`]), the whole text and the span to extract.
pub fn prompt(now_line: &str, facts: &[String], text: &str, span: &str) -> String {
    let mut s = format!("{now_line}\n");
    if !facts.is_empty() {
        s.push_str("Known facts (an event's date is in [date: ...]; use it as `anchor`):\n");
        for f in facts {
            s.push_str(&format!("- {f}\n"));
        }
    }
    s.push_str(&format!("Text: {text}\nSpan: {span}\n"));
    s
}

/// Parse the model's JSON answer. `Ok(None)` when the model found no expression. `facts` are
/// the annotated facts of the prompt: an `anchor` is kept only when it is one of their
/// `[date: …]` values (the model copies dates, never computes them); any other anchor is
/// dropped, so the expression counts from now.
pub fn parse_answer(answer: &str, facts: &[String]) -> Result<Option<TemporalExpr>, String> {
    let v: Value = serde_json::from_str(answer.trim())
        .map_err(|e| format!("model answer is not JSON: {e}"))?;
    if v.get("kind").is_none_or(Value::is_null) {
        return Ok(None);
    }
    let mut e = TemporalExpr::from_json(&v)?;
    e.anchor = e.anchor.take().and_then(|a| known_anchor(a.trim(), facts));
    Ok(Some(e))
}

/// The fact date an anchor names, or `None` when it names none (or says `now`).
fn known_anchor(anchor: &str, facts: &[String]) -> Option<String> {
    let date = anchor.get(..10)?;
    facts
        .iter()
        .filter_map(|f| {
            f.rsplit_once("[date: ")
                .map(|(_, d)| d.trim_end_matches(']'))
        })
        .flat_map(|d| d.split(", "))
        .any(|d| d == date)
        .then(|| date.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_is_strict_and_parses_answers() {
        let s = schema();
        assert_eq!(s["additionalProperties"], json!(false));
        let props = s["properties"].as_object().unwrap();
        assert_eq!(s["required"].as_array().unwrap().len(), props.len());
        let mut answer = serde_json::Map::new();
        for k in props.keys() {
            answer.insert(k.clone(), Value::Null);
        }
        answer.insert("kind".into(), json!("relative"));
        answer.insert(
            "offset".into(),
            json!({"years": null, "months": null, "weeks": 1, "days": null, "hours": null, "minutes": null}),
        );
        answer.insert("anchor".into(), json!("2026-12-10"));
        let answer = Value::Object(answer).to_string();
        let facts = ["Релиз 10 декабря 2026 [date: 2026-12-10]".to_string()];
        let e = parse_answer(&answer, &facts).unwrap().unwrap();
        assert_eq!(e.offset.unwrap().weeks, Some(1.0));
        assert_eq!(e.anchor.as_deref(), Some("2026-12-10"));
        assert_eq!(parse_answer(r#"{"kind": null}"#, &[]).unwrap(), None);
    }

    #[test]
    fn an_anchor_that_is_not_a_known_fact_date_is_dropped() {
        let ans = |anchor: &str| {
            format!(r#"{{"kind": "relative", "offset": {{"days": 1}}, "anchor": "{anchor}"}}"#)
        };
        let facts = ["Экзамен 3 марта [date: 2027-03-03]".to_string()];
        // the model computed "tomorrow" itself: counted from now instead
        let e = parse_answer(&ans("2026-12-02"), &facts).unwrap().unwrap();
        assert_eq!(e.anchor, None);
        let e = parse_answer(&ans("2026-12-02"), &[]).unwrap().unwrap();
        assert_eq!(e.anchor, None);
        // a copied fact date (also with a time appended) is kept as the date
        let e = parse_answer(&ans("2027-03-03T00:00+03:00"), &facts)
            .unwrap()
            .unwrap();
        assert_eq!(e.anchor.as_deref(), Some("2027-03-03"));
    }

    fn now() -> ZonedDateTime {
        "2026-12-01T09:48:00+03:00[Europe/Moscow]".parse().unwrap()
    }

    #[test]
    fn known_fact_dates_are_resolved_for_the_anchor() {
        let facts = vec![
            "День рождения мамы — 20 декабря".to_string(),
            "The release is on December 10, 2026".to_string(),
            "Мама любит тюльпаны".to_string(),
        ];
        let got = annotate_facts(&facts, &now(), &Prefs::default());
        assert_eq!(got[0], "День рождения мамы — 20 декабря [date: 2026-12-20]");
        assert_eq!(
            got[1],
            "The release is on December 10, 2026 [date: 2026-12-10]"
        );
        assert_eq!(got[2], "Мама любит тюльпаны");
        let p = prompt(
            "Сейчас: …",
            &got,
            "за 3 дня до дня рождения мамы",
            "за 3 дня до дня рождения мамы",
        );
        assert!(p.contains("use it as `anchor`"), "{p}");
        assert!(
            p.contains("- День рождения мамы — 20 декабря [date: 2026-12-20]\n"),
            "{p}"
        );
    }

    #[test]
    fn a_past_date_without_a_year_anchors_to_its_next_occurrence() {
        let got = annotate_facts(
            &["Годовщина свадьбы — 5 марта".into()],
            &now(),
            &Prefs::default(),
        );
        assert_eq!(got[0], "Годовщина свадьбы — 5 марта [date: 2027-03-05]");
    }

    #[test]
    fn system_prompt_explains_anchor_and_time_of_day() {
        for needle in [
            "[date: ...]",
            "Never count from now",
            "обеденный перерыв = noon",
            "end of the working hours",
            "Examples",
        ] {
            assert!(SYSTEM.contains(needle), "{needle}");
        }
        // every example answer is a valid expression in the schema's field names
        let fields = schema()["properties"].as_object().unwrap().clone();
        for line in SYSTEM
            .lines()
            .filter(|l| l.starts_with("- \"") && l.contains("-> {"))
        {
            let json = &line[line.find("-> ").unwrap() + 3..];
            let v: Value = serde_json::from_str(json).unwrap_or_else(|e| panic!("{line}: {e}"));
            for k in v.as_object().unwrap().keys() {
                assert!(fields.contains_key(k), "{line}: unknown field {k}");
            }
            TemporalExpr::from_json(&v).unwrap_or_else(|e| panic!("{line}: {e}"));
        }
    }
}
