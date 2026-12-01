//! Evaluation set `temporal-ru-en` (spec: temporal, "Evaluation set"): case format, matching a
//! resolution against the expected value, and the per-category report. The model side
//! (model-only and full-pipeline runs) lives in `lh eval temporal`, which brings the model.

use std::collections::BTreeMap;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::Deserialize;
use serde_json::Value;

use crate::parse::parse_rules;
use crate::prefs::Prefs;
use crate::resolve::{Resolution, When, iso, resolve};
use crate::{Lang, TemporalExpr};

/// One case of the set (one JSON object per line).
#[derive(Debug, Clone, Deserialize)]
pub struct Case {
    pub id: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub lang: Option<Lang>,
    pub text: String,
    /// The moment the text was said, RFC 3339 with offset.
    pub now: String,
    pub tz: String,
    #[serde(default)]
    pub prefs: Option<Value>,
    /// Known facts the text may refer to ("Релиз 10 декабря 2026").
    #[serde(default)]
    pub facts: Vec<String>,
    /// The rules must cover this case (false: it needs the model).
    #[serde(default = "yes")]
    pub rules: bool,
    /// The gold expression (documentation and resolver cross-check).
    #[serde(default)]
    pub expr: Option<Value>,
    pub expect: Value,
    #[serde(default)]
    pub note: Option<String>,
}

fn yes() -> bool {
    true
}

impl Case {
    pub fn now(&self) -> Result<Timestamp, String> {
        self.now
            .parse()
            .map_err(|e| format!("{}: bad now `{}`: {e}", self.id, self.now))
    }

    pub fn zone(&self) -> Result<TimeZone, String> {
        TimeZone::get(&self.tz).map_err(|e| format!("{}: bad tz `{}`: {e}", self.id, self.tz))
    }

    pub fn preferences(&self) -> Result<Prefs, String> {
        let mut p = Prefs::default();
        if let Some(v) = &self.prefs {
            p.apply_json(v).map_err(|e| format!("{}: {e}", self.id))?;
        }
        Ok(p)
    }

    pub fn language(&self) -> Lang {
        self.lang.unwrap_or_else(|| Lang::detect(&self.text))
    }

    /// Resolve one expression in this case's context.
    pub fn resolve(&self, e: &TemporalExpr) -> Result<Resolution, String> {
        resolve(e, self.now()?, &self.zone()?, &self.preferences()?)
    }
}

/// Parse a JSONL set; blank lines and `#` comments are skipped.
pub fn load(text: &str) -> Result<Vec<Case>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let c: Case =
            serde_json::from_str(l).map_err(|e| format!("line {}: bad case: {e}", n + 1))?;
        out.push(c);
    }
    Ok(out)
}

fn point_value(r: &Resolution) -> Option<String> {
    r.primary()
}

/// Whether a resolution (or error) is the expected result.
pub fn matches(res: &Result<Resolution, String>, expect: &Value) -> bool {
    if expect.get("error").is_some() {
        return res.is_err();
    }
    let Ok(r) = res else { return false };
    if let Some(list) = expect.get("ambiguous").and_then(Value::as_array) {
        let Resolution::Ambiguous { candidates, .. } = r else {
            return false;
        };
        let got: Vec<Option<String>> = candidates.iter().map(point_value).collect();
        let want: Vec<Option<String>> = list.iter().map(|v| v.as_str().map(String::from)).collect();
        return got == want;
    }
    if r.is_ambiguous() {
        return false;
    }
    if let Some(v) = expect.get("value").and_then(Value::as_str)
        && point_value(r).as_deref() != Some(v)
    {
        return false;
    }
    if let Some(rr) = expect.get("rrule").and_then(Value::as_str) {
        match r {
            Resolution::Recurrence { rrule, .. } if rrule == rr => {}
            _ => return false,
        }
    }
    if expect.get("start").is_some() || expect.get("end").is_some() {
        let Resolution::Range { start, end } = r else {
            return false;
        };
        if expect.get("start").and_then(Value::as_str) != Some(start.value().as_str())
            || expect.get("end").and_then(Value::as_str) != Some(end.value().as_str())
        {
            return false;
        }
    }
    if let Some(i) = expect.get("iso").and_then(Value::as_str) {
        let Resolution::Duration { iso, seconds, .. } = r else {
            return false;
        };
        if iso != i {
            return false;
        }
        if let Some(s) = expect.get("seconds")
            && s.as_i64() != *seconds
        {
            return false;
        }
    }
    if let Some(u) = expect.get("user_value").and_then(Value::as_str) {
        let Resolution::Point(p) = r else {
            return false;
        };
        if p.user_value.as_ref().map(iso).as_deref() != Some(u) {
            return false;
        }
    }
    // a bare `value` must not silently match a range or a duration
    if expect.get("value").is_some()
        && expect.get("rrule").is_none()
        && !matches!(r, Resolution::Point(_) | Resolution::Recurrence { .. })
    {
        return false;
    }
    let _ = When::Day;
    true
}

/// What the rules did with a case.
#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    Pass,
    Fail(String),
    /// The rules did not produce exactly one expression (spans for the model remain).
    NotCovered(Vec<String>),
}

/// The rules' single expression for a case, if they cover the whole of it.
pub fn rule_expr(text: &str) -> Result<TemporalExpr, Vec<String>> {
    let p = parse_rules(text);
    if p.fully_covered() && p.found.len() == 1 {
        return Ok(p.found[0].expr.clone());
    }
    let mut spans: Vec<String> = p.uncovered.iter().map(|s| s.text.clone()).collect();
    if p.found.len() > 1 {
        spans.extend(
            p.found
                .iter()
                .map(|f| format!("[{} rule matches] {}", p.found.len(), f.text)),
        );
    }
    if spans.is_empty() {
        spans.push(text.to_string());
    }
    Err(spans)
}

pub fn run_rules(c: &Case) -> Verdict {
    match rule_expr(&c.text) {
        Err(spans) => Verdict::NotCovered(spans),
        Ok(e) => {
            let r = c.resolve(&e);
            if matches(&r, &c.expect) {
                Verdict::Pass
            } else {
                Verdict::Fail(format!(
                    "expr {} → {} (expected {})",
                    e.to_json(),
                    match &r {
                        Ok(r) => r.to_json(c.language()).to_string(),
                        Err(e) => format!("error: {e}"),
                    },
                    c.expect
                ))
            }
        }
    }
}

/// Pass/total per category and overall.
#[derive(Debug, Clone, Default)]
pub struct Score {
    pub by_category: BTreeMap<String, (usize, usize)>,
}

impl Score {
    pub fn add(&mut self, category: &str, pass: bool) {
        let e = self.by_category.entry(category.to_string()).or_default();
        e.1 += 1;
        if pass {
            e.0 += 1;
        }
    }

    pub fn total(&self) -> (usize, usize) {
        self.by_category
            .values()
            .fold((0, 0), |(a, b), (p, t)| (a + p, b + t))
    }

    pub fn accuracy(&self) -> f64 {
        let (p, t) = self.total();
        if t == 0 { 0.0 } else { p as f64 / t as f64 }
    }

    /// A table: one line per category, then the total.
    pub fn table(&self, title: &str) -> String {
        let mut s = format!("{title}\n");
        for (cat, (p, t)) in &self.by_category {
            s.push_str(&format!(
                "  {cat:<14} {p:>4}/{t:<4} {:>6.1}%\n",
                100.0 * *p as f64 / (*t).max(1) as f64
            ));
        }
        let (p, t) = self.total();
        s.push_str(&format!(
            "  {:<14} {p:>4}/{t:<4} {:>6.1}%\n",
            "total",
            100.0 * self.accuracy()
        ));
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn matching_rules() {
        let c: Case = serde_json::from_value(json!({
            "id": "x", "text": "в следующий четверг после обеда",
            "now": "2026-12-01T09:48:00+03:00", "tz": "Europe/Moscow",
            "expect": {"ambiguous": ["2026-12-03T14:00:00+03:00", "2026-12-10T14:00:00+03:00"]}
        }))
        .unwrap();
        assert_eq!(run_rules(&c), Verdict::Pass);
        let mut c2 = c.clone();
        c2.prefs = Some(json!({"next_weekday_rule": "next_week"}));
        c2.expect = json!({"value": "2026-12-10T14:00:00+03:00"});
        assert_eq!(run_rules(&c2), Verdict::Pass);
        c2.expect = json!({"value": "2026-12-03T14:00:00+03:00"});
        assert!(matches!(run_rules(&c2), Verdict::Fail(_)));
    }
}
