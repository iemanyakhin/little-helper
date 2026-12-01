//! Model fallback for spans the rules do not cover (spec: temporal, "Rules before the model";
//! design §3): the request is a strict structured-output schema of one expression, so the model
//! extracts structure and never computes a date. The caller sends it and resolves the answer.

use serde_json::{Value, json};

use crate::expr::TemporalExpr;

/// System prompt of the extraction call.
pub const SYSTEM: &str = "You extract one temporal expression from a span of user text into JSON. Never compute a date yourself: describe what was said (weekday + which, offset from now, part of day, clock time as said). Use `anchor` only when the span is relative to a known event whose date is given in the known facts (anchor = that date, ISO 8601). Clock times: write HH:MM as said; set hour12 when the hour was said without morning/evening/am/pm. Russian: \"полдевятого\" = 08:30, \"без четверти три\" = 02:45, \"вечерком\" = evening, \"часиков в десять\" = 10:00 with hour12. Set kind to null when the span holds no date or time.";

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

/// The user message: context line, known facts (never private ones; the caller filters), the
/// whole text and the span to extract.
pub fn prompt(now_line: &str, facts: &[String], text: &str, span: &str) -> String {
    let mut s = format!("{now_line}\n");
    if !facts.is_empty() {
        s.push_str("Known facts:\n");
        for f in facts {
            s.push_str(&format!("- {f}\n"));
        }
    }
    s.push_str(&format!("Text: {text}\nSpan: {span}\n"));
    s
}

/// Parse the model's JSON answer. `Ok(None)` when the model found no expression.
pub fn parse_answer(answer: &str) -> Result<Option<TemporalExpr>, String> {
    let v: Value = serde_json::from_str(answer.trim())
        .map_err(|e| format!("model answer is not JSON: {e}"))?;
    if v.get("kind").is_none_or(Value::is_null) {
        return Ok(None);
    }
    TemporalExpr::from_json(&v).map(Some)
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
        let e = parse_answer(&Value::Object(answer).to_string())
            .unwrap()
            .unwrap();
        assert_eq!(e.offset.unwrap().weeks, Some(1.0));
        assert_eq!(e.anchor.as_deref(), Some("2026-12-10"));
        assert_eq!(parse_answer(r#"{"kind": null}"#).unwrap(), None);
    }
}
