//! List views and the "what now" ranking (spec: tasks-lists; add-tasks-lists design §3, §8–10).
//! Pure functions over task items and projects at a given "now": no storage, no model, so
//! every rule is tested with a fixed clock.

use std::collections::BTreeMap;

use jiff::civil::Date;
use jiff::{Timestamp, ToSpan, ZonedDateTime};
use lh_proto::{
    ENERGIES, NextGroup, NowAnswer, NowFilters, Project, ProjectRow, RankedAction, SuggestedDate,
    TaskItem, WaitingRow,
};

/// Days after today that still count as "due soon".
pub const SOON_DAYS: i64 = 3;
/// "What now" answer size: default and largest.
pub const NOW_DEFAULT: usize = 5;
pub const NOW_MAX: usize = 50;

/// A stored date value: a civil day in the user's zone or an instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    Day(Date),
    At(Timestamp),
}

/// The value of a suggested date (`None` when ambiguous or unreadable).
pub fn when(d: &SuggestedDate) -> Option<When> {
    let v = d.value.as_deref()?.trim();
    if v.len() == 10 {
        return v.parse::<Date>().ok().map(When::Day);
    }
    if let Ok(t) = v.parse::<Timestamp>() {
        return Some(When::At(t));
    }
    v.get(..10)?.parse::<Date>().ok().map(When::Day)
}

/// The civil day of a value in the zone of `now`.
fn day_of(w: When, now: &ZonedDateTime) -> Date {
    match w {
        When::Day(d) => d,
        When::At(t) => t.to_zoned_datetime(now.time_zone().clone()).date(),
    }
}

/// Sort instant of a value: a day starts at its midnight in the zone of `now`.
fn instant(w: When, now: &ZonedDateTime) -> Timestamp {
    match w {
        When::At(t) => t,
        When::Day(d) => now
            .time_zone()
            .to_ambiguous_zoned_datetime(d.to_datetime(jiff::civil::Time::midnight()))
            .compatible()
            .map(|z| z.timestamp())
            .unwrap_or(Timestamp::MIN),
    }
}

/// Hidden until its defer date: a day after today, or an instant after now.
pub fn is_deferred(it: &TaskItem, now: &ZonedDateTime) -> bool {
    match it.defer_until.as_ref().and_then(when) {
        Some(When::Day(d)) => d > now.date(),
        Some(When::At(t)) => t > now.timestamp(),
        None => false,
    }
}

/// Urgency class of a due date: 0 overdue, 1 due today, 2 due within [`SOON_DAYS`], 3 other.
pub fn urgency(due: Option<&SuggestedDate>, now: &ZonedDateTime) -> u8 {
    let Some(w) = due.and_then(when) else {
        return 3;
    };
    let today = now.date();
    let overdue = match w {
        When::Day(d) => d < today,
        When::At(t) => t < now.timestamp(),
    };
    if overdue {
        return 0;
    }
    let day = day_of(w, now);
    let soon = today
        .checked_add(SOON_DAYS.days())
        .unwrap_or(jiff::civil::Date::MAX);
    if day == today {
        1
    } else if day <= soon {
        2
    } else {
        3
    }
}

/// Whether a waiting item's follow-up (or an action's due date) has passed.
pub fn is_overdue(it: &TaskItem, now: &ZonedDateTime) -> bool {
    it.due.as_ref().and_then(when).is_some() && urgency(it.due.as_ref(), now) == 0
}

/// Ranking order: urgency, due instant (none last), age, id.
fn order_key(it: &TaskItem, now: &ZonedDateTime) -> (u8, Timestamp, String, String) {
    let due = it
        .due
        .as_ref()
        .and_then(when)
        .map(|w| instant(w, now))
        .unwrap_or(Timestamp::MAX);
    (
        urgency(it.due.as_ref(), now),
        due,
        it.created_at.clone(),
        it.id.clone(),
    )
}

fn sort_items(items: &mut [TaskItem], now: &ZonedDateTime) {
    items.sort_by_cached_key(|it| order_key(it, now));
}

/// Minutes from `15`, `15m`, `15 min`, `1h`, `1h30m`, `90мин`, `2ч`, `1ч 30м` (1..=1440).
pub fn parse_minutes(s: &str) -> Result<u32, String> {
    let bad = || format!("cannot read the time `{s}`: give minutes like 15, 15m, 1h, 1h30m");
    let t: String = s
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if t.is_empty() {
        return Err(bad());
    }
    let mut total: u64 = 0;
    let mut rest = t.as_str();
    let mut parts = 0;
    while !rest.is_empty() {
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 {
            return Err(bad());
        }
        let n: u64 = rest[..digits].parse().map_err(|_| bad())?;
        rest = &rest[digits..];
        let unit: String = rest.chars().take_while(|c| c.is_alphabetic()).collect();
        rest = &rest[unit.len()..];
        let mult = match unit.as_str() {
            "" if parts == 0 && rest.is_empty() => 1,
            "" => return Err(bad()),
            "m" | "min" | "mins" | "minute" | "minutes" | "м" | "мин" | "минут" | "минуты"
            | "минута" => 1,
            "h" | "hr" | "hrs" | "hour" | "hours" | "ч" | "час" | "часа" | "часов" => {
                60
            }
            _ => return Err(bad()),
        };
        total = total.saturating_add(n.saturating_mul(mult));
        parts += 1;
    }
    if total == 0 || total > 1440 {
        return Err(format!(
            "the time `{s}` must be between 1 minute and 24 hours"
        ));
    }
    Ok(total as u32)
}

/// Position of an energy level (`low` 0 … `high` 2).
pub fn energy_rank(e: &str) -> Option<usize> {
    let e = match e.trim().to_lowercase().as_str() {
        "med" => "medium".to_string(),
        x => x.to_string(),
    };
    ENERGIES.iter().position(|x| *x == e)
}

/// Active and without any `next` item (deferred ones count).
pub fn is_stalled(p: &Project, items: &[TaskItem]) -> bool {
    p.status == "active"
        && !items
            .iter()
            .any(|it| it.status == "next" && it.project_id.as_deref() == Some(p.id.as_str()))
}

/// Rows of the project list with counts and the stalled flag (input order kept).
pub fn project_rows(projects: &[Project], items: &[TaskItem]) -> Vec<ProjectRow> {
    projects
        .iter()
        .map(|p| {
            let count = |status: &str| {
                items
                    .iter()
                    .filter(|it| {
                        it.status == status && it.project_id.as_deref() == Some(p.id.as_str())
                    })
                    .count() as u32
            };
            ProjectRow {
                project: p.clone(),
                next_actions: count("next"),
                waiting: count("waiting"),
                stalled: is_stalled(p, items),
            }
        })
        .collect()
}

/// Next actions grouped by context: groups by name, then items without a context.
pub fn group_next(items: &[TaskItem], now: &ZonedDateTime, deferred: bool) -> Vec<NextGroup> {
    let mut open: Vec<TaskItem> = items
        .iter()
        .filter(|it| it.status == "next" && (deferred || !is_deferred(it, now)))
        .cloned()
        .collect();
    sort_items(&mut open, now);
    let mut named: BTreeMap<String, Vec<TaskItem>> = BTreeMap::new();
    let mut none = Vec::new();
    for it in open {
        if it.contexts.is_empty() {
            none.push(it);
            continue;
        }
        let mut seen: Vec<&str> = Vec::new();
        for c in &it.contexts {
            if !seen.contains(&c.as_str()) {
                seen.push(c);
                named.entry(c.clone()).or_default().push(it.clone());
            }
        }
    }
    let mut out: Vec<NextGroup> = named
        .into_iter()
        .map(|(c, items)| NextGroup {
            context: Some(c),
            items,
        })
        .collect();
    if !none.is_empty() {
        out.push(NextGroup {
            context: None,
            items: none,
        });
    }
    out
}

/// Waiting items by follow-up date (none last), then age; overdue flagged.
pub fn waiting_rows(items: &[TaskItem], now: &ZonedDateTime) -> Vec<WaitingRow> {
    let mut w: Vec<TaskItem> = items
        .iter()
        .filter(|it| it.status == "waiting")
        .cloned()
        .collect();
    w.sort_by_cached_key(|it| {
        let due = it
            .due
            .as_ref()
            .and_then(when)
            .map(|v| instant(v, now))
            .unwrap_or(Timestamp::MAX);
        (due, it.created_at.clone(), it.id.clone())
    });
    w.into_iter()
        .map(|item| WaitingRow {
            overdue: is_overdue(&item, now),
            item,
        })
        .collect()
}

/// Why an item is where it is, for clients and the agent.
fn reasons(it: &TaskItem, f: &NowFilters, now: &ZonedDateTime) -> Vec<String> {
    let mut r = Vec::new();
    if let Some(d) = it.due.as_ref() {
        match when(d) {
            Some(w) => {
                let day = day_of(w, now);
                match urgency(Some(d), now) {
                    0 => r.push(format!("overdue since {day}")),
                    1 => r.push("due today".into()),
                    _ => r.push(format!("due {day}")),
                }
            }
            None if !d.candidates.is_empty() => r.push("due date to clarify".into()),
            None => {}
        }
    }
    if !f.contexts.is_empty()
        && let Some(c) = it.contexts.iter().find(|c| f.contexts.contains(c))
    {
        r.push(format!("context {c}"));
    }
    if f.time_min.is_some() {
        match it.estimate_min {
            Some(m) => r.push(format!("fits {m} min")),
            None => r.push("no estimate".into()),
        }
    }
    if f.energy.is_some()
        && let Some(e) = &it.energy
    {
        r.push(format!("energy {e}"));
    }
    r
}

/// Whether an open, non-deferred next action passes the filters (design §10).
fn matches(it: &TaskItem, f: &NowFilters, max_energy: Option<usize>) -> bool {
    if !f.contexts.is_empty()
        && !it.contexts.is_empty()
        && !it.contexts.iter().any(|c| f.contexts.contains(c))
    {
        return false;
    }
    if let (Some(t), Some(m)) = (f.time_min, it.estimate_min)
        && m > t
    {
        return false;
    }
    if let (Some(max), Some(e)) = (max_energy, it.energy.as_deref().and_then(energy_rank))
        && e > max
    {
        return false;
    }
    true
}

/// The "what now" answer: filtered and ranked next actions, the total before the limit, and
/// stalled projects. `f.limit` is clamped to 1..=[`NOW_MAX`].
pub fn rank(
    items: &[TaskItem],
    projects: &[Project],
    mut f: NowFilters,
    now: &ZonedDateTime,
) -> NowAnswer {
    f.limit = f.limit.clamp(1, NOW_MAX);
    let max_energy = f.energy.as_deref().and_then(energy_rank);
    let mut found: Vec<TaskItem> = items
        .iter()
        .filter(|it| it.status == "next" && !is_deferred(it, now) && matches(it, &f, max_energy))
        .cloned()
        .collect();
    sort_items(&mut found, now);
    let total = found.len();
    let actions = found
        .into_iter()
        .take(f.limit)
        .map(|item| RankedAction {
            reasons: reasons(&item, &f, now),
            project: item
                .project_id
                .as_ref()
                .and_then(|id| projects.iter().find(|p| &p.id == id))
                .cloned(),
            item,
        })
        .collect();
    NowAnswer {
        now: now.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string(),
        actions,
        total,
        stalled_projects: projects
            .iter()
            .filter(|p| is_stalled(p, items))
            .cloned()
            .collect(),
        filters: f,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> ZonedDateTime {
        "2026-12-01T09:48:00+03:00[Europe/Moscow]".parse().unwrap()
    }

    fn day(v: &str) -> SuggestedDate {
        SuggestedDate {
            text: v.into(),
            value: Some(v.into()),
            ..SuggestedDate::default()
        }
    }

    fn item(id: &str, created: &str) -> TaskItem {
        TaskItem {
            id: id.into(),
            title: id.into(),
            notes: None,
            status: "next".into(),
            contexts: vec![],
            project_id: None,
            energy: None,
            estimate_min: None,
            due: None,
            defer_until: None,
            waiting_on: None,
            waiting_person_id: None,
            inbox_id: None,
            created_at: created.into(),
            updated_at: created.into(),
            completed_at: None,
            planned_start: None,
            blocked_by: Vec::new(),
        }
    }

    #[test]
    fn date_classes() {
        let n = now();
        assert_eq!(urgency(Some(&day("2026-11-30")), &n), 0);
        assert_eq!(urgency(Some(&day("2026-12-01")), &n), 1);
        assert_eq!(urgency(Some(&day("2026-12-04")), &n), 2);
        assert_eq!(urgency(Some(&day("2026-12-05")), &n), 3);
        assert_eq!(urgency(None, &n), 3);
        // an instant earlier today is overdue; later today is due today
        assert_eq!(urgency(Some(&day("2026-12-01T09:00:00+03:00")), &n), 0);
        assert_eq!(urgency(Some(&day("2026-12-01T18:00:00+03:00")), &n), 1);
        // ambiguous: no value
        let amb = SuggestedDate {
            text: "x".into(),
            candidates: vec!["2026-12-03".into(), "2026-12-10".into()],
            ..SuggestedDate::default()
        };
        assert_eq!(urgency(Some(&amb), &n), 3);
        let mut it = item("a", "1");
        it.defer_until = Some(day("2026-12-02"));
        assert!(is_deferred(&it, &n));
        it.defer_until = Some(day("2026-12-01"));
        assert!(!is_deferred(&it, &n));
        it.defer_until = Some(day("2026-12-01T12:00:00+03:00"));
        assert!(is_deferred(&it, &n));
    }

    #[test]
    fn minutes() {
        for (s, m) in [
            ("15", 15),
            ("15m", 15),
            ("15 min", 15),
            ("1h", 60),
            ("1h30m", 90),
            ("90мин", 90),
            ("2ч", 120),
            ("1ч 30м", 90),
        ] {
            assert_eq!(parse_minutes(s), Ok(m), "{s}");
        }
        for s in ["", "soon", "0", "25h", "15x", "1h30"] {
            assert!(parse_minutes(s).is_err(), "{s}");
        }
    }

    #[test]
    fn ranking_order_and_reasons() {
        let n = now();
        let mut a = item("no-due", "2026-11-01");
        let mut b = item("week", "2026-11-02");
        b.due = Some(day("2026-12-08"));
        let mut c = item("soon", "2026-11-03");
        c.due = Some(day("2026-12-03"));
        let mut d = item("today", "2026-11-04");
        d.due = Some(day("2026-12-01"));
        let mut e = item("late", "2026-11-05");
        e.due = Some(day("2026-11-30"));
        let mut old = item("older-no-due", "2026-10-01");
        old.status = "next".into();
        a.status = "next".into();
        let ans = rank(
            &[a, b, c, d, e, old],
            &[],
            NowFilters {
                limit: 10,
                ..NowFilters::default()
            },
            &n,
        );
        let ids: Vec<&str> = ans.actions.iter().map(|r| r.item.id.as_str()).collect();
        assert_eq!(
            ids,
            ["late", "today", "soon", "week", "older-no-due", "no-due"]
        );
        assert_eq!(ans.actions[0].reasons, ["overdue since 2026-11-30"]);
        assert_eq!(ans.actions[1].reasons, ["due today"]);
        assert_eq!(ans.actions[2].reasons, ["due 2026-12-03"]);
        assert_eq!(ans.now, "2026-12-01T09:48:00+03:00");
    }

    #[test]
    fn filters_keep_items_without_values() {
        let n = now();
        let mut a = item("fits", "1");
        a.contexts = vec!["@телефон".into()];
        a.estimate_min = Some(10);
        a.energy = Some("low".into());
        let mut b = item("too-long", "2");
        b.contexts = vec!["@телефон".into()];
        b.estimate_min = Some(30);
        let mut c = item("elsewhere", "3");
        c.contexts = vec!["@компьютер".into()];
        let mut d = item("too-hard", "4");
        d.energy = Some("high".into());
        let e = item("anywhere", "5");
        let mut done = item("done", "6");
        done.status = "done".into();
        let ans = rank(
            &[a, b, c, d, e, done],
            &[],
            NowFilters {
                contexts: vec!["@телефон".into()],
                time_min: Some(15),
                energy: Some("low".into()),
                limit: 1,
            },
            &n,
        );
        assert_eq!(ans.total, 2);
        assert_eq!(ans.actions.len(), 1);
        assert_eq!(ans.actions[0].item.id, "fits");
        assert_eq!(
            ans.actions[0].reasons,
            ["context @телефон", "fits 10 min", "energy low"]
        );
    }

    #[test]
    fn groups_and_stalled() {
        let n = now();
        let mut a = item("a", "1");
        a.contexts = vec!["@телефон".into(), "@компьютер".into()];
        let mut b = item("b", "2");
        b.contexts = vec!["@дом".into()];
        let c = item("c", "3");
        let mut d = item("d", "4");
        d.defer_until = Some(day("2026-12-10"));
        let g = group_next(&[a.clone(), b, c, d.clone()], &n, false);
        let names: Vec<Option<&str>> = g.iter().map(|g| g.context.as_deref()).collect();
        assert_eq!(
            names,
            [Some("@дом"), Some("@компьютер"), Some("@телефон"), None]
        );
        assert_eq!(g[3].items.len(), 1);
        assert_eq!(group_next(&[d.clone()], &n, true)[0].items.len(), 1);
        let p = Project {
            id: "p".into(),
            outcome: "o".into(),
            status: "active".into(),
            created_at: "1".into(),
            updated_at: "1".into(),
            completed_at: None,
        };
        assert!(is_stalled(&p, &[a.clone()]));
        d.project_id = Some("p".into());
        assert!(!is_stalled(&p, &[d.clone()]), "a deferred action counts");
        let rows = project_rows(std::slice::from_ref(&p), &[d]);
        assert_eq!((rows[0].next_actions, rows[0].stalled), (1, false));
    }
}
