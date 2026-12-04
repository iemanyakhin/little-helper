//! The plan (Gantt) of a workspace project, a task project or a goal (change add-gantt; spec:
//! plan-gantt). Pure: inputs are the stored records, today's date, the zone, the capacity and
//! the week start, so every rule is tested with a fixed date. [`crate::plans`] loads the
//! records and applies changes.
//!
//! Bars: start = planned start, else «отложить до», else today; length = the estimate in
//! working days ([`crate::diagrams::DAY_MINUTES`]), else until the due date, else one day.
//! Lag, weekly load against the capacity, dependency warnings and the critical chain are
//! computed here too; the model never computes any of them.

use std::collections::{BTreeMap, HashMap, HashSet};

use jiff::civil::Date;
use jiff::tz::TimeZone;
use lh_core::i18n::Lang;
use lh_proto::calendar::CalendarEvent;
use lh_proto::goals::{Goal, KeyResult};
use lh_proto::plan::{
    LinkProposal, Milestone, PlanBar, PlanLink, PlanMilestone, PlanProject, PlanView, WeekLoad,
};
use lh_proto::{Project, TaskItem};
use lh_time::cal::{add_days, days_between, wd_index};

use crate::diagrams::estimate_days;
use crate::goals::{date_of, target_date};

/// Most weeks the load is computed for.
pub const MAX_WEEKS: usize = 60;
/// Days shown after today when nothing is planned later.
pub const MIN_AHEAD_DAYS: i64 = 13;

/// A task project with its items and milestones.
pub struct PlanProjectInput {
    pub project: Project,
    pub items: Vec<TaskItem>,
    pub milestones: Vec<Milestone>,
}

/// A goal with its key results.
pub struct PlanGoalInput {
    pub goal: Goal,
    pub key_results: Vec<KeyResult>,
}

/// Everything the plan is computed from.
pub struct PlanInput<'a> {
    /// `workspace`, `goal` or `project`.
    pub scope: &'a str,
    pub id: &'a str,
    pub title: &'a str,
    pub projects: &'a [PlanProjectInput],
    /// Goals whose targets and key results are milestones; on a goal plan the first one is
    /// the goal itself and also gets a span bar.
    pub goals: &'a [PlanGoalInput],
    /// Meetings bound to this plan (milestones).
    pub meetings: &'a [CalendarEvent],
    /// Every busy meeting in the span (weekly meeting hours).
    pub all_meetings: &'a [CalendarEvent],
    /// Every task item (dependencies may point outside the plan; the load counts all
    /// projects).
    pub all: &'a [TaskItem],
    pub proposals: &'a [LinkProposal],
    pub today: Date,
    pub zone: &'a TimeZone,
    pub capacity_h: f64,
    /// Monday = 0 … Sunday = 6.
    pub week_start: usize,
    pub lang: Lang,
}

fn word(lang: Lang, ru: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Ru => ru,
        Lang::En => en,
    }
}

fn day(d: Date, n: i64) -> Date {
    add_days(d, n).unwrap_or(d)
}

fn parse_day(s: &str) -> Option<Date> {
    s.get(..10).and_then(|x| x.parse().ok())
}

/// `(start, inclusive end, start_from, status, lag_days)` of an item, or `None` for items a
/// plan does not show (someday, reference, trashed).
pub fn task_span(
    it: &TaskItem,
    today: Date,
    zone: &TimeZone,
) -> Option<(Date, Date, &'static str, &'static str, i64)> {
    let due = it.due.as_ref().and_then(target_date);
    let defer = it.defer_until.as_ref().and_then(target_date);
    let planned = it.planned_start.as_deref().and_then(parse_day);
    match it.status.as_str() {
        "done" => {
            let end = it
                .completed_at
                .as_deref()
                .and_then(|t| date_of(t, zone))
                .or_else(|| date_of(&it.updated_at, zone))
                .unwrap_or(today);
            let start = planned
                .or(defer)
                .or_else(|| date_of(&it.created_at, zone))
                .filter(|s| *s <= end)
                .unwrap_or(end);
            Some((start, end, "done", "done", 0))
        }
        "next" | "waiting" => {
            let (start, from) = match (planned, defer) {
                (Some(p), _) => (p, "planned"),
                (None, Some(d)) => (d, "defer"),
                (None, None) => (today, "today"),
            };
            let end = if it.estimate_min.is_some_and(|m| m > 0) {
                day(start, estimate_days(it.estimate_min) - 1)
            } else if let Some(d) = due {
                d.max(start)
            } else {
                start
            };
            let open = if it.status == "waiting" {
                "waiting"
            } else if due.is_some() {
                "active"
            } else {
                "planned"
            };
            match due {
                Some(d) if d < today => {
                    // past due and not done: the bar runs until today
                    Some((
                        start.min(d),
                        end.max(today),
                        from,
                        "overdue",
                        days_between(d, today),
                    ))
                }
                Some(d) => Some((start, end, from, open, days_between(d, end).max(0))),
                None => Some((start, end, from, open, 0)),
            }
        }
        _ => None,
    }
}

fn is_open(it: &TaskItem) -> bool {
    it.status == "next" || it.status == "waiting"
}

/// Adding «`task_id` waits for `blocked_by`» would close a loop (or links an item to itself).
pub fn would_cycle(all: &[TaskItem], task_id: &str, blocked_by: &str) -> bool {
    if task_id == blocked_by {
        return true;
    }
    let deps: HashMap<&str, &[String]> = all
        .iter()
        .map(|t| (t.id.as_str(), t.blocked_by.as_slice()))
        .collect();
    let mut stack = vec![blocked_by];
    let mut seen = HashSet::new();
    while let Some(cur) = stack.pop() {
        if cur == task_id {
            return true;
        }
        if !seen.insert(cur) {
            continue;
        }
        if let Some(ds) = deps.get(cur) {
            stack.extend(ds.iter().map(String::as_str));
        }
    }
    false
}

/// The longest chain of dependent bars by length in days (open and done bars alike), first
/// to last; empty when no two bars on the plan are linked.
pub fn critical_chain(bars: &[PlanBar]) -> Vec<String> {
    let by_id: HashMap<&str, &PlanBar> = bars.iter().map(|b| (b.id.as_str(), b)).collect();
    let linked = bars
        .iter()
        .any(|b| b.blocked_by.iter().any(|d| by_id.contains_key(d.as_str())));
    if !linked {
        return Vec::new();
    }
    fn len(b: &PlanBar) -> i64 {
        match (parse_day(&b.start), parse_day(&b.end)) {
            (Some(s), Some(e)) => days_between(s, e) + 1,
            _ => 1,
        }
    }
    // best[id] = (total length of the longest chain ending at id, previous id)
    fn walk<'a>(
        id: &'a str,
        by_id: &HashMap<&'a str, &'a PlanBar>,
        best: &mut HashMap<&'a str, (i64, Option<&'a str>)>,
        on_path: &mut HashSet<&'a str>,
    ) -> i64 {
        if let Some((v, _)) = best.get(id) {
            return *v;
        }
        let Some(b) = by_id.get(id) else { return 0 };
        on_path.insert(id);
        let mut top: (i64, Option<&'a str>) = (0, None);
        for d in &b.blocked_by {
            let Some((key, _)) = by_id.get_key_value(d.as_str()) else {
                continue;
            };
            if on_path.contains(key) {
                continue; // a loop in old data: never followed
            }
            let v = walk(key, by_id, best, on_path);
            if v > top.0 {
                top = (v, Some(key));
            }
        }
        on_path.remove(id);
        let total = top.0 + len(b);
        best.insert(id, (total, top.1));
        total
    }
    let mut best = HashMap::new();
    let mut end: Option<(&str, i64)> = None;
    for b in bars {
        let v = walk(&b.id, &by_id, &mut best, &mut HashSet::new());
        if end.is_none_or(|(_, e)| v > e) {
            end = Some((&b.id, v));
        }
    }
    let mut chain = Vec::new();
    let mut cur = end.map(|(id, _)| id);
    while let Some(id) = cur {
        chain.push(id.to_string());
        cur = best.get(id).and_then(|(_, p)| *p);
    }
    chain.reverse();
    if chain.len() < 2 { Vec::new() } else { chain }
}

/// The first day of the week holding `d`.
pub fn week_of(d: Date, week_start: usize) -> Date {
    let back = (wd_index(d) + 7 - week_start % 7) % 7;
    day(d, -(back as i64))
}

/// Hours of an event (timed, busy, not cancelled), and its local start date.
pub fn meeting_hours(e: &CalendarEvent) -> Option<(Date, f64)> {
    if e.all_day || e.status == "cancelled" {
        return None;
    }
    let s = e.start.parse::<jiff::Timestamp>().ok()?;
    let en = e.end.parse::<jiff::Timestamp>().ok()?;
    let mins = (en.as_second() - s.as_second()).max(0) as f64 / 60.0;
    Some((parse_day(&e.start)?, mins / 60.0))
}

/// Estimated hours of open items spread evenly over the days of their bars from today on.
fn spread(it: &TaskItem, today: Date, zone: &TimeZone) -> Vec<(Date, f64)> {
    let Some(m) = it.estimate_min.filter(|m| *m > 0) else {
        return Vec::new();
    };
    if !is_open(it) {
        return Vec::new();
    }
    let Some((start, end, ..)) = task_span(it, today, zone) else {
        return Vec::new();
    };
    let from = start.max(today);
    let to = end.max(from);
    let n = days_between(from, to) + 1;
    let per = f64::from(m) / 60.0 / n as f64;
    (0..n).map(|i| (day(from, i), per)).collect()
}

/// Weekly load from `from` to `to` (both rounded to whole weeks).
pub fn week_loads(
    i: &PlanInput<'_>,
    plan_ids: &HashSet<&str>,
    from: Date,
    to: Date,
) -> Vec<WeekLoad> {
    let first = week_of(from, i.week_start);
    let mut hours: BTreeMap<Date, (f64, f64, f64)> = BTreeMap::new();
    let mut w = first;
    while w <= to && hours.len() < MAX_WEEKS {
        hours.insert(w, (0.0, 0.0, 0.0));
        w = day(w, 7);
    }
    for it in i.all {
        for (d, h) in spread(it, i.today, i.zone) {
            if let Some(e) = hours.get_mut(&week_of(d, i.week_start)) {
                e.0 += h;
                if plan_ids.contains(it.id.as_str()) {
                    e.1 += h;
                }
            }
        }
    }
    for e in i.all_meetings.iter().filter(|e| e.busy) {
        if let Some((d, h)) = meeting_hours(e)
            && let Some(x) = hours.get_mut(&week_of(d, i.week_start))
        {
            x.2 += h;
        }
    }
    let round = |v: f64| (v * 10.0).round() / 10.0;
    hours
        .into_iter()
        .map(|(start, (all, plan, meet))| WeekLoad {
            start: start.to_string(),
            end: day(start, 6).to_string(),
            hours: round(all),
            plan_hours: round(plan),
            meeting_hours: round(meet),
            capacity_h: i.capacity_h,
            over: all > i.capacity_h + 1e-9,
        })
        .collect()
}

fn hhmm(e: &CalendarEvent) -> Option<String> {
    e.start.get(11..16).map(str::to_string)
}

/// The whole plan.
pub fn compute(i: &PlanInput<'_>) -> PlanView {
    let lang = i.lang;
    let by_id: HashMap<&str, &TaskItem> = i.all.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut bars: Vec<PlanBar> = Vec::new();
    let mut milestones: Vec<PlanMilestone> = Vec::new();

    // the goal's own span on a goal plan
    if i.scope == "goal"
        && let Some(g) = i.goals.first()
    {
        let start = g.goal.start_date.parse::<Date>().ok();
        let target = g.goal.target.as_ref().and_then(target_date);
        if let (Some(s), Some(t)) = (start, target) {
            bars.push(PlanBar {
                id: g.goal.id.clone(),
                kind: "goal".into(),
                title: g.goal.title.clone(),
                section: word(lang, "Цель", "Goal").into(),
                project_id: None,
                start: s.min(t).to_string(),
                end: t.to_string(),
                start_from: "goal".into(),
                status: if g.goal.status == "done" {
                    "done"
                } else {
                    "active"
                }
                .into(),
                estimate_min: None,
                due: Some(t.to_string()),
                lag_days: 0,
                blocked_by: vec![],
                blocked: false,
                warnings: vec![],
                critical: false,
                editable: false,
            });
        }
    }

    let mut seen: HashSet<&str> = HashSet::new();
    for p in i.projects {
        let mut rows: Vec<PlanBar> = Vec::new();
        for it in &p.items {
            if !seen.insert(&it.id) {
                continue;
            }
            let Some((start, end, from, status, lag)) = task_span(it, i.today, i.zone) else {
                continue;
            };
            let mut warnings = Vec::new();
            let mut blocked = false;
            if is_open(it) {
                for d in &it.blocked_by {
                    let Some(b) = by_id.get(d.as_str()) else {
                        continue;
                    };
                    if is_open(b) {
                        blocked = true;
                        if let Some((_, b_end, ..)) = task_span(b, i.today, i.zone)
                            && b_end >= start
                            && !warnings.iter().any(|w| w == "starts_before_blocker")
                        {
                            warnings.push("starts_before_blocker".to_string());
                        }
                    }
                }
                if blocked {
                    warnings.insert(0, "blocked".to_string());
                }
                if lag > 0 {
                    warnings.push("late".to_string());
                }
            }
            rows.push(PlanBar {
                id: it.id.clone(),
                kind: "task".into(),
                title: it.title.clone(),
                section: p.project.outcome.clone(),
                project_id: Some(p.project.id.clone()),
                start: start.to_string(),
                end: end.to_string(),
                start_from: from.into(),
                status: status.into(),
                estimate_min: it.estimate_min,
                due: it.due.as_ref().and_then(target_date).map(|d| d.to_string()),
                lag_days: lag,
                blocked_by: it.blocked_by.clone(),
                blocked,
                warnings,
                critical: false,
                editable: is_open(it),
            });
        }
        rows.sort_by(|a, b| (&a.start, &a.end, &a.title).cmp(&(&b.start, &b.end, &b.title)));
        bars.extend(rows);
        for m in &p.milestones {
            milestones.push(PlanMilestone {
                id: m.id.clone(),
                kind: "milestone".into(),
                title: m.title.clone(),
                date: m.date.clone(),
                done: m.done_at.is_some(),
                editable: true,
                owner_id: Some(p.project.id.clone()),
                time: None,
            });
        }
    }

    for g in i.goals.iter().filter(|g| g.goal.status != "dropped") {
        let target = g.goal.target.as_ref().and_then(target_date);
        for k in &g.key_results {
            let done_on = k
                .done_at
                .as_deref()
                .and_then(|t| date_of(t, i.zone))
                .filter(|_| k.done);
            let date = done_on
                .or_else(|| k.due_date.as_deref().and_then(parse_day))
                .or(target);
            if let Some(date) = date {
                milestones.push(PlanMilestone {
                    id: k.id.clone(),
                    kind: "key_result".into(),
                    title: k.title.clone(),
                    date: date.to_string(),
                    done: k.done,
                    editable: !k.done,
                    owner_id: Some(g.goal.id.clone()),
                    time: None,
                });
            }
        }
        if let Some(t) = target {
            milestones.push(PlanMilestone {
                id: format!("target:{}", g.goal.id),
                kind: "goal_target".into(),
                title: format!(
                    "{}: {}",
                    word(lang, "Срок цели", "Goal target"),
                    g.goal.title
                ),
                date: t.to_string(),
                done: g.goal.status == "done",
                editable: false,
                owner_id: Some(g.goal.id.clone()),
                time: None,
            });
        }
    }

    for e in i.meetings.iter().filter(|e| e.status != "cancelled") {
        if let Some(d) = parse_day(&e.start) {
            milestones.push(PlanMilestone {
                id: format!("meeting:{}", crate::people::event_key(e)),
                kind: "meeting".into(),
                title: e.title.clone(),
                date: d.to_string(),
                done: d < i.today,
                editable: false,
                owner_id: None,
                time: if e.all_day { None } else { hhmm(e) },
            });
        }
    }
    milestones.sort_by(|a, b| (&a.date, &a.time, &a.title).cmp(&(&b.date, &b.time, &b.title)));

    // dependency arrows between bars on this plan
    let on_plan: HashSet<String> = bars.iter().map(|b| b.id.clone()).collect();
    let mut links: Vec<PlanLink> = Vec::new();
    for b in &bars {
        for d in &b.blocked_by {
            if on_plan.contains(d) {
                links.push(PlanLink {
                    from: d.clone(),
                    to: b.id.clone(),
                    status: "confirmed".into(),
                    reason: None,
                });
            }
        }
    }
    for p in i.proposals {
        let dup = links
            .iter()
            .any(|l| l.from == p.blocked_by && l.to == p.task_id);
        if !dup && on_plan.contains(&p.task_id) && on_plan.contains(&p.blocked_by) {
            links.push(PlanLink {
                from: p.blocked_by.clone(),
                to: p.task_id.clone(),
                status: "proposed".into(),
                reason: p.reason.clone(),
            });
        }
    }

    let critical = critical_chain(&bars);
    for b in &mut bars {
        b.critical = critical.contains(&b.id);
    }

    // span
    let mut from = i.today;
    let mut to = day(i.today, MIN_AHEAD_DAYS);
    for b in &bars {
        if let (Some(s), Some(e)) = (parse_day(&b.start), parse_day(&b.end)) {
            from = from.min(s);
            to = to.max(e);
        }
    }
    for m in &milestones {
        if let Some(d) = parse_day(&m.date) {
            from = from.min(d);
            to = to.max(d);
        }
    }
    let plan_ids: HashSet<&str> = bars.iter().map(|b| b.id.as_str()).collect();
    let weeks = week_loads(i, &plan_ids, from.max(week_of(i.today, i.week_start)), to);

    PlanView {
        scope: i.scope.into(),
        id: i.id.into(),
        title: i.title.into(),
        today: i.today.to_string(),
        from: from.to_string(),
        to: to.to_string(),
        bars,
        milestones,
        links,
        weeks,
        capacity_h: i.capacity_h,
        critical,
        projects: i
            .projects
            .iter()
            .map(|p| PlanProject {
                id: p.project.id.clone(),
                outcome: p.project.outcome.clone(),
            })
            .collect(),
        calendar_stale: false,
    }
}

/// Shift a date string by `days` (a move keeps the due date the same distance from the
/// start).
pub fn shift(s: &str, days: i64) -> Option<String> {
    parse_day(s).map(|d| day(d, days).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lh_proto::SuggestedDate;

    fn d(s: &str) -> Date {
        s.parse().unwrap()
    }

    fn sd(v: &str) -> SuggestedDate {
        SuggestedDate {
            text: v.into(),
            value: Some(v.into()),
            ..SuggestedDate::default()
        }
    }

    fn task(id: &str, status: &str) -> TaskItem {
        TaskItem {
            id: id.into(),
            title: format!("task {id}"),
            notes: None,
            status: status.into(),
            contexts: vec![],
            project_id: Some("p".into()),
            energy: None,
            estimate_min: None,
            due: None,
            defer_until: None,
            waiting_on: None,
            waiting_person_id: None,
            inbox_id: None,
            created_at: "2026-11-20T09:00:00Z".into(),
            updated_at: "2026-11-25T09:00:00Z".into(),
            completed_at: None,
            planned_start: None,
            blocked_by: Vec::new(),
        }
    }

    fn zone() -> TimeZone {
        TimeZone::get("Europe/Moscow").unwrap()
    }

    fn project(items: Vec<TaskItem>) -> PlanProjectInput {
        PlanProjectInput {
            project: Project {
                id: "p".into(),
                outcome: "Кухня".into(),
                status: "active".into(),
                created_at: "a".into(),
                updated_at: "a".into(),
                completed_at: None,
            },
            items,
            milestones: vec![Milestone {
                id: "m".into(),
                project_id: "p".into(),
                title: "Замер".into(),
                date: "2026-12-10".into(),
                done_at: None,
                created_at: "a".into(),
                updated_at: "a".into(),
            }],
        }
    }

    fn input<'a>(
        projects: &'a [PlanProjectInput],
        all: &'a [TaskItem],
        z: &'a TimeZone,
    ) -> PlanInput<'a> {
        PlanInput {
            scope: "project",
            id: "p",
            title: "Кухня",
            projects,
            goals: &[],
            meetings: &[],
            all_meetings: &[],
            all,
            proposals: &[],
            today: d("2026-12-01"),
            zone: z,
            capacity_h: 10.0,
            week_start: 0,
            lang: Lang::Ru,
        }
    }

    /// plan-gantt "Bars from planned start, defer or today" with a fixed date.
    #[test]
    fn bars_start_from_planned_defer_or_today() {
        let today = d("2026-12-01");
        let z = zone();
        let mut planned = task("a", "next");
        planned.planned_start = Some("2026-12-03".into());
        planned.estimate_min = Some(16 * 60);
        assert_eq!(
            task_span(&planned, today, &z),
            Some((d("2026-12-03"), d("2026-12-04"), "planned", "planned", 0))
        );
        let mut deferred = task("b", "waiting");
        deferred.defer_until = Some(sd("2026-12-05"));
        assert_eq!(
            task_span(&deferred, today, &z),
            Some((d("2026-12-05"), d("2026-12-05"), "defer", "waiting", 0))
        );
        let mut until_due = task("c", "next");
        until_due.due = Some(sd("2026-12-09"));
        assert_eq!(
            task_span(&until_due, today, &z),
            Some((d("2026-12-01"), d("2026-12-09"), "today", "active", 0))
        );
        let undated = task("d", "next");
        assert_eq!(
            task_span(&undated, today, &z),
            Some((today, today, "today", "planned", 0))
        );
        for s in ["someday", "reference", "trashed"] {
            assert_eq!(task_span(&task("x", s), today, &z), None);
        }
    }

    /// plan-gantt "Lag is computed by code".
    #[test]
    fn lag_of_late_and_overdue_items() {
        let today = d("2026-12-01");
        let z = zone();
        let mut late = task("a", "next");
        late.planned_start = Some("2026-12-08".into());
        late.estimate_min = Some(3 * 8 * 60);
        late.due = Some(sd("2026-12-09"));
        let (_, end, _, status, lag) = task_span(&late, today, &z).unwrap();
        assert_eq!((end, status, lag), (d("2026-12-10"), "active", 1));
        let mut overdue = task("b", "next");
        overdue.due = Some(sd("2026-11-27"));
        assert_eq!(
            task_span(&overdue, today, &z),
            Some((d("2026-11-27"), today, "today", "overdue", 4))
        );
        let items = vec![late.clone(), overdue.clone()];
        let ps = [project(items.clone())];
        let v = compute(&input(&ps, &items, &z));
        let b = v.bars.iter().find(|b| b.id == "a").unwrap();
        assert_eq!(b.warnings, vec!["late"]);
    }

    /// plan-gantt "Weekly overload against the capacity".
    #[test]
    fn weekly_overload_against_capacity() {
        let z = zone();
        // 16 h over 2 days in week of 30 Nov; capacity 10 h
        let mut big = task("a", "next");
        big.planned_start = Some("2026-12-02".into());
        big.estimate_min = Some(16 * 60);
        // 4 h the week after, another project
        let mut other = task("o", "next");
        other.project_id = Some("q".into());
        other.planned_start = Some("2026-12-08".into());
        other.estimate_min = Some(4 * 60);
        let all = vec![big.clone(), other];
        let ps = [project(vec![big])];
        let v = compute(&input(&ps, &all, &z));
        assert_eq!(v.weeks[0].start, "2026-11-30");
        assert_eq!(v.weeks[0].hours, 16.0);
        assert_eq!(v.weeks[0].plan_hours, 16.0);
        assert!(v.weeks[0].over);
        assert_eq!(v.weeks[1].hours, 4.0);
        assert_eq!(v.weeks[1].plan_hours, 0.0);
        assert!(!v.weeks[1].over);
    }

    /// plan-gantt "A dependency loop is refused".
    #[test]
    fn cycles_are_detected() {
        let a = task("a", "next");
        let mut b = task("b", "next");
        b.blocked_by = vec!["a".into()];
        let mut c = task("c", "next");
        c.blocked_by = vec!["b".into()];
        let all = vec![a, b, c];
        assert!(would_cycle(&all, "a", "c"), "a ← c closes a ← c ← b ← a");
        assert!(would_cycle(&all, "a", "a"));
        assert!(!would_cycle(&all, "c", "a"));
    }

    /// plan-gantt "Blocked items are warned" and "Critical chain only with dependencies".
    #[test]
    fn blocked_warnings_and_critical_chain() {
        let z = zone();
        let mut a = task("a", "next");
        a.estimate_min = Some(3 * 8 * 60); // 1–3 Dec
        let mut b = task("b", "next");
        b.blocked_by = vec!["a".into()];
        b.planned_start = Some("2026-12-02".into()); // before a ends
        let mut c = task("c", "next");
        c.planned_start = Some("2026-12-01".into());
        c.estimate_min = Some(8 * 60);
        let items = vec![a, b, c];
        let ps = [project(items.clone())];
        let v = compute(&input(&ps, &items, &z));
        let b = v.bars.iter().find(|x| x.id == "b").unwrap();
        assert!(b.blocked);
        assert_eq!(b.warnings, vec!["blocked", "starts_before_blocker"]);
        assert_eq!(v.critical, vec!["a", "b"]);
        assert_eq!(v.links.len(), 1);
        assert_eq!(v.links[0].status, "confirmed");
        // without dependencies there is no chain
        let plain: Vec<TaskItem> = items
            .iter()
            .cloned()
            .map(|mut t| {
                t.blocked_by.clear();
                t
            })
            .collect();
        let ps = [project(plain.clone())];
        assert!(compute(&input(&ps, &plain, &z)).critical.is_empty());
    }

    #[test]
    fn proposed_links_are_listed_dashed() {
        let z = zone();
        let items = vec![task("a", "next"), task("b", "next")];
        let ps = [project(items.clone())];
        let props = [LinkProposal {
            task_id: "b".into(),
            blocked_by: "a".into(),
            reason: Some("сначала замер".into()),
        }];
        let mut i = input(&ps, &items, &z);
        i.proposals = &props;
        let v = compute(&i);
        assert_eq!(v.links.len(), 1);
        assert_eq!(v.links[0].status, "proposed");
        assert!(v.critical.is_empty(), "proposed links do not make a chain");
        assert!(!v.bars.iter().any(|b| b.blocked));
    }

    /// plan-gantt "Milestones, key results and meetings".
    #[test]
    fn milestones_key_results_and_meetings() {
        let z = zone();
        let goal = Goal {
            id: "g".into(),
            title: "Кухня к НГ".into(),
            level: "project".into(),
            area: "personal".into(),
            framework: "okr".into(),
            why: None,
            status: "active".into(),
            start_date: "2026-11-01".into(),
            target: Some(sd("2026-12-31")),
            project_ids: vec!["p".into()],
            next_action_id: None,
            if_then: vec![],
            review_rrule: None,
            created_at: "a".into(),
            updated_at: "a".into(),
            completed_at: None,
        };
        let kr = |id: &str, due: Option<&str>| KeyResult {
            id: id.into(),
            goal_id: "g".into(),
            kind: "milestone".into(),
            title: format!("kr {id}"),
            unit: None,
            start: None,
            target: None,
            current: None,
            done: false,
            position: 0,
            created_at: "a".into(),
            updated_at: "a".into(),
            done_at: None,
            due_date: due.map(str::to_string),
        };
        let goals = [PlanGoalInput {
            goal,
            key_results: vec![kr("k1", Some("2026-12-15")), kr("k2", None)],
        }];
        let meeting = CalendarEvent {
            calendar_id: "c".into(),
            account_id: "a".into(),
            calendar: "Work".into(),
            uid: "u".into(),
            instance: "i".into(),
            title: "Встреча с прорабом".into(),
            location: None,
            start: "2026-12-04T10:00:00+03:00".into(),
            end: "2026-12-04T11:00:00+03:00".into(),
            all_day: false,
            tz: None,
            status: "confirmed".into(),
            busy: true,
            recurring: false,
            attendees: vec![],
        };
        let items = vec![task("a", "next")];
        let ps = [project(items.clone())];
        let meetings = [meeting];
        let mut i = input(&ps, &items, &z);
        i.scope = "goal";
        i.goals = &goals;
        i.meetings = &meetings;
        i.all_meetings = &meetings;
        let v = compute(&i);
        let got: Vec<(&str, &str, &str)> = v
            .milestones
            .iter()
            .map(|m| (m.kind.as_str(), m.title.as_str(), m.date.as_str()))
            .collect();
        assert_eq!(
            got,
            vec![
                ("meeting", "Встреча с прорабом", "2026-12-04"),
                ("milestone", "Замер", "2026-12-10"),
                ("key_result", "kr k1", "2026-12-15"),
                ("key_result", "kr k2", "2026-12-31"),
                ("goal_target", "Срок цели: Кухня к НГ", "2026-12-31"),
            ]
        );
        assert_eq!(v.milestones[0].time.as_deref(), Some("10:00"));
        assert_eq!(v.bars[0].kind, "goal");
        assert_eq!(v.from, "2026-11-01");
        assert_eq!(v.to, "2026-12-31");
        assert_eq!(v.weeks[0].meeting_hours, 1.0);
    }

    #[test]
    fn week_start_follows_prefs() {
        assert_eq!(week_of(d("2026-12-03"), 0), d("2026-11-30"));
        assert_eq!(week_of(d("2026-12-03"), 6), d("2026-11-29"));
        assert_eq!(shift("2026-12-30", 3).as_deref(), Some("2027-01-02"));
    }
}
