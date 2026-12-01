//! User preferences of the resolver and user time rules stored in memory (spec: temporal,
//! "Deterministic resolver", "Ambiguity is asked once"; design §4).
//!
//! A rule is a memory fact of kind `rule` whose text carries a machine-readable marker, e.g.
//! `«Следующий четверг» — четверг следующей недели [time-rule] next-weekday=next-week`.

use serde_json::Value;

use crate::expr::{PartOfDay, Wd};

/// Marker that starts the machine-readable part of a rule fact.
pub const RULE_MARKER: &str = "[time-rule]";

/// A wall-clock time `HH:MM` (24:00 allowed: the end of the day).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Hm {
    pub h: i8,
    pub m: i8,
}

impl Hm {
    pub const fn new(h: i8, m: i8) -> Hm {
        Hm { h, m }
    }

    pub fn parse(s: &str) -> Result<Hm, String> {
        let s = s.trim();
        let (h, m) = s
            .split_once(':')
            .ok_or_else(|| format!("bad time `{s}`, expected HH:MM"))?;
        let h: i8 = h
            .trim()
            .parse()
            .map_err(|_| format!("bad time `{s}`, expected HH:MM"))?;
        let m: i8 = m
            .trim()
            .get(..2)
            .unwrap_or(m)
            .parse()
            .map_err(|_| format!("bad time `{s}`, expected HH:MM"))?;
        if !(0..=24).contains(&h) || !(0..=59).contains(&m) || (h == 24 && m != 0) {
            return Err(format!("time out of range: `{s}`"));
        }
        Ok(Hm { h, m })
    }
}

impl std::fmt::Display for Hm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:02}:{:02}", self.h, self.m)
    }
}

/// How to read "следующий <день>" / "next <weekday>" when the nearest occurrence and the one
/// in next calendar week differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextRule {
    Nearest,
    NextWeek,
}

impl NextRule {
    pub fn as_str(self) -> &'static str {
        match self {
            NextRule::Nearest => "nearest",
            NextRule::NextWeek => "next-week",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Prefs {
    /// Default clock time of each part of the day (index: [`PartOfDay`] order).
    pub part_of_day: [Hm; 5],
    pub week_start: Wd,
    /// `None`: ask.
    pub next_weekday_rule: Option<NextRule>,
    /// Clock time of vague deadlines ("к концу недели").
    pub deadline_time: Hm,
    /// The day that ends the week for deadlines.
    pub end_of_week_day: Wd,
    /// A bare 12-hour time picks the reading inside these hours; both inside = ambiguous.
    pub day_hours: (Hm, Hm),
    /// The user's working hours (context line).
    pub working_hours: (Hm, Hm),
}

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs {
            part_of_day: [
                Hm::new(9, 0),
                Hm::new(12, 0),
                Hm::new(14, 0),
                Hm::new(19, 0),
                Hm::new(23, 0),
            ],
            week_start: Wd::Mon,
            next_weekday_rule: None,
            deadline_time: Hm::new(18, 0),
            end_of_week_day: Wd::Fri,
            day_hours: (Hm::new(7, 0), Hm::new(22, 0)),
            working_hours: (Hm::new(10, 0), Hm::new(19, 0)),
        }
    }
}

fn pod_index(p: PartOfDay) -> usize {
    PartOfDay::ALL.iter().position(|x| *x == p).unwrap_or(0)
}

fn range(s: &str) -> Result<(Hm, Hm), String> {
    let (a, b) = s
        .split_once(['-', '–'])
        .ok_or_else(|| format!("bad range `{s}`, expected HH:MM-HH:MM"))?;
    Ok((Hm::parse(a)?, Hm::parse(b)?))
}

impl Prefs {
    pub fn pod(&self, p: PartOfDay) -> Hm {
        self.part_of_day[pod_index(p)]
    }

    pub fn set_pod(&mut self, p: PartOfDay, t: Hm) {
        self.part_of_day[pod_index(p)] = t;
    }

    /// Apply overrides in the skill's JSON form: `{"part_of_day": {"evening": "20:00"},
    /// "week_start": "sun", "next_weekday_rule": "next_week", "deadline_time": "17:00",
    /// "end_of_week_day": "sun", "day_hours": ["07:00", "22:00"], "working_hours": [...]}`.
    pub fn apply_json(&mut self, v: &Value) -> Result<(), String> {
        let Some(map) = v.as_object() else {
            return Err("prefs must be a JSON object".into());
        };
        for (k, v) in map {
            let s = || {
                v.as_str()
                    .ok_or_else(|| format!("prefs.{k} must be a string"))
            };
            let pair = || -> Result<(Hm, Hm), String> {
                let a = v
                    .as_array()
                    .filter(|a| a.len() == 2)
                    .ok_or_else(|| format!("prefs.{k} must be [\"HH:MM\", \"HH:MM\"]"))?;
                Ok((
                    Hm::parse(a[0].as_str().unwrap_or(""))?,
                    Hm::parse(a[1].as_str().unwrap_or(""))?,
                ))
            };
            match k.as_str() {
                "part_of_day" => {
                    let m = v.as_object().ok_or("prefs.part_of_day must be an object")?;
                    for (p, t) in m {
                        let p = PartOfDay::parse(p)
                            .ok_or_else(|| format!("unknown part of day `{p}`"))?;
                        self.set_pod(p, Hm::parse(t.as_str().unwrap_or(""))?);
                    }
                }
                "week_start" => {
                    self.week_start = Wd::parse(s()?).ok_or("bad week_start")?;
                }
                "end_of_week_day" => {
                    self.end_of_week_day = Wd::parse(s()?).ok_or("bad end_of_week_day")?;
                }
                "next_weekday_rule" => {
                    self.next_weekday_rule = match v.as_str() {
                        None => None,
                        Some("nearest") => Some(NextRule::Nearest),
                        Some("next_week" | "next-week") => Some(NextRule::NextWeek),
                        Some(o) => return Err(format!("bad next_weekday_rule `{o}`")),
                    }
                }
                "deadline_time" => self.deadline_time = Hm::parse(s()?)?,
                "day_hours" => self.day_hours = pair()?,
                "working_hours" => self.working_hours = pair()?,
                other => return Err(format!("unknown preference `{other}`")),
            }
        }
        Ok(())
    }

    /// Apply the `[time-rule] key=value …` part of a rule fact. Returns how many settings were
    /// applied; unknown keys and bad values are skipped.
    pub fn apply_rule_text(&mut self, text: &str) -> usize {
        let Some(i) = text.find(RULE_MARKER) else {
            return 0;
        };
        let mut n = 0;
        for item in text[i + RULE_MARKER.len()..].split([' ', ';', ',']) {
            let Some((k, v)) = item.split_once('=') else {
                continue;
            };
            let v = v.trim().trim_end_matches('.');
            let ok = match k.trim() {
                "next-weekday" => match v {
                    "nearest" => {
                        self.next_weekday_rule = Some(NextRule::Nearest);
                        true
                    }
                    "next-week" | "next_week" => {
                        self.next_weekday_rule = Some(NextRule::NextWeek);
                        true
                    }
                    _ => false,
                },
                "week-start" => Wd::parse(v).map(|w| self.week_start = w).is_some(),
                "end-of-week" => Wd::parse(v).map(|w| self.end_of_week_day = w).is_some(),
                "deadline-time" => Hm::parse(v).map(|t| self.deadline_time = t).is_ok(),
                "working-hours" => range(v).map(|r| self.working_hours = r).is_ok(),
                p => match (PartOfDay::parse(p), Hm::parse(v)) {
                    (Some(p), Ok(t)) => {
                        self.set_pod(p, t);
                        true
                    }
                    _ => false,
                },
            };
            if ok {
                n += 1;
            }
        }
        n
    }
}

/// The marker text for one rule, e.g. `[time-rule] next-weekday=next-week`.
pub fn rule_marker(key: &str, value: &str) -> String {
    format!("{RULE_MARKER} {key}={value}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn defaults_match_the_spec() {
        let p = Prefs::default();
        assert_eq!(p.pod(PartOfDay::Morning), Hm::new(9, 0));
        assert_eq!(p.pod(PartOfDay::Noon), Hm::new(12, 0));
        assert_eq!(p.pod(PartOfDay::Afternoon), Hm::new(14, 0));
        assert_eq!(p.pod(PartOfDay::Evening), Hm::new(19, 0));
        assert_eq!(p.pod(PartOfDay::Night), Hm::new(23, 0));
    }

    #[test]
    fn rule_text_is_applied() {
        let mut p = Prefs::default();
        let n = p.apply_rule_text(
            "«Следующий четверг» — четверг следующей недели [time-rule] next-weekday=next-week",
        );
        assert_eq!(n, 1);
        assert_eq!(p.next_weekday_rule, Some(NextRule::NextWeek));
        assert_eq!(
            p.apply_rule_text("Вечер — это 20:00 [time-rule] evening=20:00"),
            1
        );
        assert_eq!(p.pod(PartOfDay::Evening), Hm::new(20, 0));
        assert_eq!(p.apply_rule_text("без маркера next-weekday=nearest"), 0);
    }

    #[test]
    fn json_overrides() {
        let mut p = Prefs::default();
        p.apply_json(&json!({"part_of_day": {"evening": "20:00"}, "next_weekday_rule": "next_week", "end_of_week_day": "sun"}))
            .unwrap();
        assert_eq!(p.pod(PartOfDay::Evening), Hm::new(20, 0));
        assert_eq!(p.next_weekday_rule, Some(NextRule::NextWeek));
        assert_eq!(p.end_of_week_day, Wd::Sun);
        assert!(p.apply_json(&json!({"nope": 1})).is_err());
    }
}
