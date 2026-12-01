//! `TemporalExpr`: one temporal expression as extracted from text (spec: temporal, "Temporal
//! expressions"). It mirrors the `temporal-extract-compute` skill schema. Relative kinds never
//! carry a computed date: the resolver computes it.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Absolute,
    Relative,
    Weekday,
    PartOfDay,
    Duration,
    Range,
    Recurrence,
    VagueDeadline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartOfDay {
    Morning,
    Noon,
    Afternoon,
    Evening,
    Night,
}

impl PartOfDay {
    pub const ALL: [PartOfDay; 5] = [
        PartOfDay::Morning,
        PartOfDay::Noon,
        PartOfDay::Afternoon,
        PartOfDay::Evening,
        PartOfDay::Night,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            PartOfDay::Morning => "morning",
            PartOfDay::Noon => "noon",
            PartOfDay::Afternoon => "afternoon",
            PartOfDay::Evening => "evening",
            PartOfDay::Night => "night",
        }
    }

    pub fn parse(s: &str) -> Option<PartOfDay> {
        PartOfDay::ALL.into_iter().find(|p| p.as_str() == s)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Wd {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

impl Wd {
    pub const ALL: [Wd; 7] = [
        Wd::Mon,
        Wd::Tue,
        Wd::Wed,
        Wd::Thu,
        Wd::Fri,
        Wd::Sat,
        Wd::Sun,
    ];

    /// Monday = 0.
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Wd {
        Wd::ALL[i % 7]
    }

    pub fn parse(s: &str) -> Option<Wd> {
        let k = s.trim().to_lowercase();
        let k = k.get(..3)?;
        crate::cal::WD_CODES
            .iter()
            .position(|c| *c == k)
            .map(Wd::from_index)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Which {
    This,
    Next,
    Nearest,
    Last,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Period {
    ThisWeek,
    NextWeek,
    LastWeek,
    ThisWeekend,
    NextWeekend,
    ThisMonth,
    NextMonth,
    ThisQuarter,
    NextQuarter,
    ThisYear,
    NextYear,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Deadline {
    EndOfDay,
    EndOfWeek,
    EndOfMonth,
    EndOfQuarter,
    EndOfYear,
}

/// Signed amounts (`offset`) or lengths (`duration`). Fractions are allowed ("полторы недели"
/// → weeks 1.5).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Amounts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub years: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub months: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weeks: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub days: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hours: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minutes: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
}

impl Amounts {
    pub fn is_empty(&self) -> bool {
        self.fields().iter().all(|f| f.is_none())
    }

    fn fields(&self) -> [Option<f64>; 7] {
        [
            self.years,
            self.months,
            self.weeks,
            self.days,
            self.hours,
            self.minutes,
            self.seconds,
        ]
    }

    /// Add `other` field by field.
    pub fn add(&mut self, other: &Amounts) {
        fn sum(a: &mut Option<f64>, b: Option<f64>) {
            if let Some(b) = b {
                *a = Some(a.unwrap_or(0.0) + b);
            }
        }
        sum(&mut self.years, other.years);
        sum(&mut self.months, other.months);
        sum(&mut self.weeks, other.weeks);
        sum(&mut self.days, other.days);
        sum(&mut self.hours, other.hours);
        sum(&mut self.minutes, other.minutes);
        sum(&mut self.seconds, other.seconds);
    }

    pub fn scaled(&self, k: f64) -> Amounts {
        let m = |v: Option<f64>| v.map(|v| v * k);
        Amounts {
            years: m(self.years),
            months: m(self.months),
            weeks: m(self.weeks),
            days: m(self.days),
            hours: m(self.hours),
            minutes: m(self.minutes),
            seconds: m(self.seconds),
        }
    }

    /// Only hours, minutes or seconds.
    pub fn clock_only(&self) -> bool {
        !self.is_empty()
            && self.years.is_none()
            && self.months.is_none()
            && self.weeks.is_none()
            && self.days.is_none()
    }
}

/// `absolute.date`: an ISO date, or the parts that were said.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DateSpec {
    Iso(String),
    Parts(DateParts),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DateParts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub month: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day: Option<i32>,
}

/// `recurrence.bymonth`: one month or several.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Months {
    One(i32),
    Many(Vec<i32>),
}

impl Months {
    pub fn list(&self) -> Vec<i32> {
        match self {
            Months::One(m) => vec![*m],
            Months::Many(v) => v.clone(),
        }
    }
}

/// One temporal expression. Every field except `kind` is optional; which fields matter depends
/// on the kind (see the skill's schema). `range.end` may omit `kind` (`{"time": "12:00"}` = the
/// same day as the start).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TemporalExpr {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<Kind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_span: Option<String>,
    /// IANA zone named in the text ("по Берлину").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tz: Option<String>,
    /// Clock time as said, `HH:MM` ("полдевятого" → 08:30).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
    /// The hour was said on a 12-hour basis without утра/вечера/am/pm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hour12: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_of_day: Option<PartOfDay>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<DateSpec>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<Amounts>,
    /// `relative`: "now" (default) or an ISO 8601 date/datetime of a known event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weekday: Option<Wd>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub which: Option<Which>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub week_offset: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub day_offset: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<Amounts>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period: Option<Period>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<Box<TemporalExpr>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<Box<TemporalExpr>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freq: Option<Freq>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interval: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub byday: Option<Vec<Wd>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ordinal: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bymonthday: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bymonth: Option<Months>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline: Option<Deadline>,
}

impl TemporalExpr {
    pub fn of(kind: Kind) -> TemporalExpr {
        TemporalExpr {
            kind: Some(kind),
            ..TemporalExpr::default()
        }
    }

    /// Parse a JSON value, ignoring `null` fields (strict structured output sends every field).
    pub fn from_json(v: &serde_json::Value) -> Result<TemporalExpr, String> {
        serde_json::from_value(strip_nulls(v.clone())).map_err(|e| format!("bad expression: {e}"))
    }

    pub fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }
}

/// Remove `null` members of objects, recursively.
pub fn strip_nulls(v: serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match v {
        Value::Object(m) => Value::Object(
            m.into_iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, v)| (k, strip_nulls(v)))
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.into_iter().map(strip_nulls).collect()),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn round_trip_and_nulls() {
        let e = TemporalExpr::from_json(&json!({
            "kind": "weekday", "weekday": "thu", "which": "next", "part_of_day": "afternoon",
            "time": null, "offset": null
        }))
        .unwrap();
        assert_eq!(e.kind, Some(Kind::Weekday));
        assert_eq!(e.weekday, Some(Wd::Thu));
        assert_eq!(
            e.to_json(),
            json!({"kind": "weekday", "weekday": "thu", "which": "next", "part_of_day": "afternoon"})
        );
        let d =
            TemporalExpr::from_json(&json!({"kind": "absolute", "date": "2026-12-03"})).unwrap();
        assert_eq!(d.date, Some(DateSpec::Iso("2026-12-03".into())));
        let p = TemporalExpr::from_json(&json!({"kind": "absolute", "date": {"day": 3}})).unwrap();
        assert!(matches!(
            p.date,
            Some(DateSpec::Parts(DateParts { day: Some(3), .. }))
        ));
        assert!(TemporalExpr::from_json(&json!({"kind": "nope"})).is_err());
    }
}
