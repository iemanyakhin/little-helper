//! Flows of a period for reflection (change add-reflection-sankey; spec: reflection-flows).
//! Pure: the service ([`crate::plans`]) gathers activities (done tasks, meetings, chats, goal
//! check-ins, contacts) with their project; this module computes periods, binds meetings to
//! projects by rules, sums the flows `period → area → project → activity kind` (or
//! `period → project → goal`) in hours or counts, and writes the facts the model may phrase.
//! People are only counted here: no name reaches a flow.

use std::collections::BTreeMap;

use jiff::civil::Date;
use lh_core::i18n::Lang;
use lh_proto::calendar::CalendarEvent;
use lh_proto::plan::{ActivityTotal, FlowLink, FlowNode, Flows, MeetingRule};
use lh_time::cal::{EN_MON, EN_MON_SHORT, RU_MON_SHORT, add_days, add_months, days_between};

use crate::plan::{meeting_hours, week_of};

/// Hours of a done task without an estimate.
pub const DEFAULT_TASK_MIN: u32 = 30;
/// Days of a 12-week cycle.
pub const CYCLE_DAYS: i64 = 84;
/// Longest custom period.
pub const MAX_CUSTOM_DAYS: i64 = 400;

const RU_MONTHS: [&str; 12] = [
    "Январь",
    "Февраль",
    "Март",
    "Апрель",
    "Май",
    "Июнь",
    "Июль",
    "Август",
    "Сентябрь",
    "Октябрь",
    "Ноябрь",
    "Декабрь",
];

fn word(lang: Lang, ru: &'static str, en: &'static str) -> &'static str {
    match lang {
        Lang::Ru => ru,
        Lang::En => en,
    }
}

fn day(d: Date, n: i64) -> Date {
    add_days(d, n).unwrap_or(d)
}

/// One activity with its project key (`ws:<id>`, `tp:<id>`) and, for check-ins, its goal.
#[derive(Debug, Clone, PartialEq)]
pub struct Activity {
    /// One of `tasks`, `meetings`, `chats`, `checkins`, `contacts`.
    pub kind: &'static str,
    pub project: Option<String>,
    pub goal: Option<String>,
    pub hours: f64,
    pub count: u32,
}

/// What a project key means for the flows.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProjectMeta {
    pub key: String,
    pub name: String,
    /// `work` or `personal` (from the goals linking it), else none.
    pub area: Option<String>,
    /// Ids of the goals linking it.
    pub goals: Vec<String>,
}

/// `(from, to)` inclusive of a period holding `anchor`.
pub fn period_range(
    period: &str,
    anchor: Date,
    week_start: usize,
    custom: Option<(Date, Date)>,
    cycle_start: Option<Date>,
) -> Result<(Date, Date), String> {
    match period {
        "week" => {
            let s = week_of(anchor, week_start);
            Ok((s, day(s, 6)))
        }
        "month" => {
            let s = anchor.first_of_month();
            Ok((s, anchor.last_of_month()))
        }
        "quarter" => {
            let m = (anchor.month() - 1) / 3 * 3 + 1;
            let s = Date::new(anchor.year(), m, 1).map_err(|e| e.to_string())?;
            let e = add_months(s, 3).map_err(|e| e.to_string())?;
            Ok((s, day(e, -1)))
        }
        "cycle" => match cycle_start {
            Some(c) => {
                let k = days_between(c, anchor).div_euclid(CYCLE_DAYS);
                let s = day(c, k * CYCLE_DAYS);
                Ok((s, day(s, CYCLE_DAYS - 1)))
            }
            None => {
                let w = week_of(anchor, week_start);
                Ok((day(w, -77), day(w, 6)))
            }
        },
        "custom" => {
            let (f, t) = custom.ok_or("a custom period needs from and to")?;
            if t < f {
                return Err("`to` is before `from`".into());
            }
            if days_between(f, t) >= MAX_CUSTOM_DAYS {
                return Err(format!("a custom period is at most {MAX_CUSTOM_DAYS} days"));
            }
            Ok((f, t))
        }
        other => Err(format!(
            "unknown period `{other}` (week, month, quarter, cycle, custom)"
        )),
    }
}

/// The period right before `(from, to)`: the previous calendar month or quarter, else the
/// same number of days.
pub fn previous_range(period: &str, from: Date, to: Date) -> (Date, Date) {
    match period {
        "month" => {
            let s = add_months(from, -1).unwrap_or(from);
            (s, day(from, -1))
        }
        "quarter" => {
            let s = add_months(from, -3).unwrap_or(from);
            (s, day(from, -1))
        }
        _ => {
            let n = days_between(from, to) + 1;
            (day(from, -n), day(from, -1))
        }
    }
}

fn mon_short(d: Date, lang: Lang) -> &'static str {
    let m = d.month() as usize - 1;
    match lang {
        Lang::Ru => RU_MON_SHORT[m],
        Lang::En => EN_MON_SHORT[m],
    }
}

fn span_label(from: Date, to: Date, lang: Lang) -> String {
    if from.year() == to.year() && from.month() == to.month() {
        format!(
            "{}–{} {} {}",
            from.day(),
            to.day(),
            mon_short(to, lang),
            to.year()
        )
    } else if from.year() == to.year() {
        format!(
            "{} {} – {} {} {}",
            from.day(),
            mon_short(from, lang),
            to.day(),
            mon_short(to, lang),
            to.year()
        )
    } else {
        format!(
            "{} {} {} – {} {} {}",
            from.day(),
            mon_short(from, lang),
            from.year(),
            to.day(),
            mon_short(to, lang),
            to.year()
        )
    }
}

/// «30 ноя – 6 дек 2026», «Ноябрь 2026», «IV кв. 2026», «12 недель: …».
pub fn period_label(period: &str, from: Date, to: Date, lang: Lang) -> String {
    match period {
        "month" => {
            let m = from.month() as usize - 1;
            let name = match lang {
                Lang::Ru => RU_MONTHS[m],
                Lang::En => EN_MON[m],
            };
            format!("{name} {}", from.year())
        }
        "quarter" => {
            let q = (from.month() - 1) / 3;
            match lang {
                Lang::Ru => format!(
                    "{} кв. {}",
                    ["I", "II", "III", "IV"][q as usize],
                    from.year()
                ),
                Lang::En => format!("Q{} {}", q + 1, from.year()),
            }
        }
        "cycle" => format!(
            "{}: {}",
            word(lang, "12 недель", "12 weeks"),
            span_label(from, to, lang)
        ),
        _ => span_label(from, to, lang),
    }
}

/// Lower case, `ё` → `е`, punctuation to spaces (except `#` and `@`), single spaces.
pub fn normalize(s: &str) -> String {
    let mapped: String = s
        .chars()
        .map(|c| {
            let c = if c == 'ё' || c == 'Ё' { 'е' } else { c };
            if c.is_alphanumeric() || c == '#' || c == '@' || c == '.' || c == '-' || c == '_' {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                ' '
            }
        })
        .collect();
    mapped.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn words(s: &str) -> Vec<String> {
    normalize(s)
        .split(' ')
        .map(|w| w.trim_matches(|c: char| c == '.' || c == '-').to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

/// A word stem good enough to match Russian forms («кухни» / «кухня»): the first four
/// letters of words longer than four.
fn stem(w: &str) -> String {
    if w.chars().count() > 4 {
        w.chars().take(4).collect()
    } else {
        w.to_string()
    }
}

fn tags(e: &CalendarEvent) -> Vec<String> {
    let mut all = words(&e.title);
    if let Some(l) = &e.location {
        all.extend(words(l));
    }
    all.into_iter()
        .filter_map(|w| w.strip_prefix('#').map(str::to_string))
        .filter(|w| !w.is_empty())
        .collect()
}

/// Why a meeting went to a project: the rule kind, or `name` (the project's name is in the
/// title).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bound {
    pub project: String,
    pub by: &'static str,
}

/// Bind a meeting to a project. Order: an explicit `#tag` (a tag rule, or a project whose
/// name is the tag), the same title, an attendee, a keyword, then the project's name in the
/// title when exactly one project fits. `None`: «Без проекта».
pub fn bind_meeting(
    e: &CalendarEvent,
    rules: &[MeetingRule],
    projects: &[ProjectMeta],
) -> Option<Bound> {
    let title = normalize(&e.title);
    let title_words = words(&e.title);
    let ev_tags = tags(e);
    let hit = |kind: &str, ok: &dyn Fn(&str) -> bool| -> Option<Bound> {
        rules
            .iter()
            .find(|r| r.kind == kind && ok(&r.value))
            .map(|r| Bound {
                project: r.project.clone(),
                by: match kind {
                    "tag" => "tag",
                    "title" => "title",
                    "attendee" => "attendee",
                    _ => "keyword",
                },
            })
    };
    if let Some(b) = hit("tag", &|v| {
        ev_tags.iter().any(|t| t == v.trim_start_matches('#'))
    }) {
        return Some(b);
    }
    for t in &ev_tags {
        let fits: Vec<&ProjectMeta> = projects
            .iter()
            .filter(|p| normalize(&p.name).replace(' ', "") == *t)
            .collect();
        if fits.len() == 1 {
            return Some(Bound {
                project: fits[0].key.clone(),
                by: "tag",
            });
        }
    }
    if let Some(b) = hit("title", &|v| v == title) {
        return Some(b);
    }
    let people: Vec<String> = e
        .attendees
        .iter()
        .flat_map(|a| [a.email.as_deref(), a.name.as_deref()])
        .flatten()
        .map(normalize)
        .collect();
    if let Some(b) = hit("attendee", &|v| people.iter().any(|p| p == v)) {
        return Some(b);
    }
    if let Some(b) = hit("keyword", &|v| {
        let kw = words(v);
        !kw.is_empty()
            && kw
                .iter()
                .all(|k| title_words.iter().any(|w| stem(w) == stem(k)))
    }) {
        return Some(b);
    }
    let named: Vec<&ProjectMeta> = projects
        .iter()
        .filter(|p| {
            let pw: Vec<String> = words(&p.name)
                .into_iter()
                .filter(|w| w.chars().count() >= 3)
                .collect();
            !pw.is_empty()
                && pw
                    .iter()
                    .all(|k| title_words.iter().any(|w| stem(w) == stem(k)))
        })
        .collect();
    if named.len() == 1 {
        return Some(Bound {
            project: named[0].key.clone(),
            by: "name",
        });
    }
    None
}

/// Projects an unassigned meeting might belong to: those sharing a word stem (4+ letters)
/// with its title, by the number of shared words.
pub fn suggest(e: &CalendarEvent, projects: &[ProjectMeta]) -> Vec<String> {
    let tw: Vec<String> = words(&e.title)
        .into_iter()
        .filter(|w| w.chars().count() >= 4)
        .map(|w| stem(&w))
        .collect();
    let mut scored: Vec<(usize, &ProjectMeta)> = projects
        .iter()
        .map(|p| {
            let n = words(&p.name)
                .iter()
                .filter(|w| w.chars().count() >= 4 && tw.contains(&stem(w)))
                .count();
            (n, p)
        })
        .filter(|(n, _)| *n > 0)
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.name.cmp(&b.1.name)));
    scored
        .into_iter()
        .take(3)
        .map(|(_, p)| p.key.clone())
        .collect()
}

/// Minutes of a meeting (0 for all-day or cancelled ones).
pub fn meeting_minutes(e: &CalendarEvent) -> u32 {
    meeting_hours(e)
        .map(|(_, h)| (h * 60.0).round() as u32)
        .unwrap_or(0)
}

pub fn kind_label(kind: &str, lang: Lang) -> &'static str {
    match kind {
        "tasks" => word(lang, "Задачи", "Tasks"),
        "meetings" => word(lang, "Встречи", "Meetings"),
        "chats" => word(lang, "Разговоры с помощником", "Chats"),
        "checkins" => word(lang, "Отметки целей", "Goal check-ins"),
        "contacts" => word(lang, "Контакты с людьми", "Contacts"),
        _ => word(lang, "Другое", "Other"),
    }
}

fn area_label(area: &str, lang: Lang) -> &'static str {
    match area {
        "work" => word(lang, "Работа", "Work"),
        "personal" => word(lang, "Личное", "Personal"),
        _ => word(lang, "Без сферы", "No area"),
    }
}

/// Everything one period's flows need.
pub struct FlowsInput<'a> {
    pub period: &'a str,
    pub from: Date,
    pub to: Date,
    /// `hours` or `count`.
    pub measure: &'a str,
    /// `activity` or `goal`.
    pub view: &'a str,
    pub activities: &'a [Activity],
    pub projects: &'a [ProjectMeta],
    /// Goal id → title.
    pub goals: &'a BTreeMap<String, String>,
    pub lang: Lang,
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Sum the flows of one period.
pub fn compute(i: &FlowsInput<'_>) -> Flows {
    let lang = i.lang;
    let meta = |key: &Option<String>| {
        key.as_ref()
            .and_then(|k| i.projects.iter().find(|p| &p.key == k))
    };
    let mut links: BTreeMap<(String, String), f64> = BTreeMap::new();
    let mut labels: BTreeMap<String, (String, String)> = BTreeMap::new(); // id → (kind, label)
    let mut totals: BTreeMap<&'static str, (u32, f64)> = BTreeMap::new();
    let period_id = "period".to_string();
    labels.insert(
        period_id.clone(),
        ("period".into(), period_label(i.period, i.from, i.to, lang)),
    );
    let mut add = |a: &str, b: &str, v: f64| {
        *links.entry((a.to_string(), b.to_string())).or_default() += v;
    };
    for a in i.activities {
        let t = totals.entry(a.kind).or_default();
        t.0 += a.count;
        t.1 += a.hours;
        let v = if i.measure == "hours" {
            a.hours
        } else {
            f64::from(a.count)
        };
        if v <= 0.0 {
            continue;
        }
        let m = meta(&a.project);
        let (pid, pname) = match m {
            Some(p) => (format!("project:{}", p.key), p.name.clone()),
            None => (
                "project:none".to_string(),
                word(lang, "Без проекта", "No project").to_string(),
            ),
        };
        labels.insert(pid.clone(), ("project".into(), pname));
        if i.view == "goal" {
            add(&period_id, &pid, v);
            let goals: Vec<String> = match &a.goal {
                Some(g) => vec![g.clone()],
                None => m.map(|p| p.goals.clone()).unwrap_or_default(),
            };
            let goals: Vec<String> = goals
                .into_iter()
                .filter(|g| i.goals.contains_key(g))
                .collect();
            if goals.is_empty() {
                let gid = "goal:none".to_string();
                labels.insert(
                    gid.clone(),
                    ("goal".into(), word(lang, "Без цели", "No goal").into()),
                );
                add(&pid, &gid, v);
            } else {
                let share = v / goals.len() as f64;
                for g in goals {
                    let gid = format!("goal:{g}");
                    labels.insert(gid.clone(), ("goal".into(), i.goals[&g].clone()));
                    add(&pid, &gid, share);
                }
            }
        } else {
            let area = m
                .and_then(|p| p.area.clone())
                .unwrap_or_else(|| "none".into());
            let aid = format!("area:{area}");
            labels.insert(aid.clone(), ("area".into(), area_label(&area, lang).into()));
            let kid = format!("activity:{}", a.kind);
            labels.insert(
                kid.clone(),
                ("activity".into(), kind_label(a.kind, lang).into()),
            );
            add(&period_id, &aid, v);
            add(&aid, &pid, v);
            add(&pid, &kid, v);
        }
    }
    let links: Vec<FlowLink> = links
        .into_iter()
        .filter(|(_, v)| *v > 0.0)
        .map(|((source, target), value)| FlowLink {
            source,
            target,
            value: round1(value),
        })
        .collect();
    let mut through: BTreeMap<&str, (f64, f64)> = BTreeMap::new();
    for l in &links {
        through.entry(l.source.as_str()).or_default().1 += l.value;
        through.entry(l.target.as_str()).or_default().0 += l.value;
    }
    let order = |k: &str| match k {
        "period" => 0,
        "area" => 1,
        "project" => 2,
        _ => 3,
    };
    let mut nodes: Vec<FlowNode> = labels
        .into_iter()
        .filter(|(id, _)| through.contains_key(id.as_str()))
        .map(|(id, (kind, label))| {
            let (i_, o) = through[id.as_str()];
            FlowNode {
                value: round1(i_.max(o)),
                id,
                kind,
                label,
            }
        })
        .collect();
    nodes.sort_by(|a, b| {
        order(&a.kind)
            .cmp(&order(&b.kind))
            .then(b.value.total_cmp(&a.value))
            .then(a.label.cmp(&b.label))
    });
    let total = round1(
        links
            .iter()
            .filter(|l| l.source == "period")
            .map(|l| l.value)
            .sum(),
    );
    let totals = lh_proto::plan::ACTIVITY_KINDS
        .iter()
        .map(|k| {
            let (c, h) = totals.get(k).copied().unwrap_or_default();
            ActivityTotal {
                kind: (*k).into(),
                label: kind_label(k, lang).into(),
                count: c,
                hours: round1(h),
            }
        })
        .collect();
    Flows {
        period: i.period.into(),
        from: i.from.to_string(),
        to: i.to.to_string(),
        label: period_label(i.period, i.from, i.to, lang),
        measure: i.measure.into(),
        view: i.view.into(),
        nodes,
        links,
        totals,
        total,
    }
}

fn unit(measure: &str, lang: Lang) -> &'static str {
    if measure == "hours" {
        word(lang, "ч", "h")
    } else {
        word(lang, "шт.", "items")
    }
}

fn num(v: f64) -> String {
    if (v - v.round()).abs() < 0.05 {
        format!("{}", v.round() as i64)
    } else {
        format!("{v:.1}")
    }
}

fn pct(v: f64, total: f64) -> u32 {
    if total <= 0.0 {
        0
    } else {
        (v / total * 100.0).round() as u32
    }
}

/// The facts the model phrases, one per line: the period, the total, each project (or goal)
/// with its share, the activity kinds, and the period before when compared. Numbers here are
/// the only numbers the answer may use.
pub fn observation_facts(
    cur: &Flows,
    prev: Option<&Flows>,
    focus_goal: Option<&str>,
    lang: Lang,
) -> String {
    let u = unit(&cur.measure, lang);
    let mut out = vec![
        format!("{}: {}", word(lang, "Период", "Period"), cur.label),
        format!("{}: {} {u}", word(lang, "Всего", "Total"), num(cur.total)),
    ];
    let level = if cur.view == "goal" {
        "goal"
    } else {
        "project"
    };
    for n in cur.nodes.iter().filter(|n| n.kind == level) {
        out.push(format!(
            "{} «{}»: {} {u} ({}%)",
            if level == "goal" {
                word(lang, "Цель", "Goal")
            } else {
                word(lang, "Проект", "Project")
            },
            n.label,
            num(n.value),
            pct(n.value, cur.total)
        ));
    }
    if let Some(g) = focus_goal {
        let v = cur
            .nodes
            .iter()
            .find(|n| n.id == format!("goal:{g}"))
            .map(|n| n.value)
            .unwrap_or(0.0);
        out.push(format!(
            "{}: {} {u} ({}%)",
            word(lang, "В эту цель", "Into this goal"),
            num(v),
            pct(v, cur.total)
        ));
    }
    for n in cur.nodes.iter().filter(|n| n.kind == "activity") {
        out.push(format!("{}: {} {u}", n.label, num(n.value)));
    }
    if let Some(p) = prev {
        out.push(format!(
            "{} ({}): {} {u}",
            word(lang, "Период до этого", "The period before"),
            p.label,
            num(p.total)
        ));
        for n in p.nodes.iter().filter(|n| n.kind == level) {
            out.push(format!(
                "{} «{}»: {} {u} ({}%)",
                word(lang, "Раньше", "Before"),
                n.label,
                num(n.value),
                pct(n.value, p.total)
            ));
        }
    }
    out.join("\n")
}

/// The plain observation when the model is off, fails or invents numbers.
pub fn observation_plain(cur: &Flows, prev: Option<&Flows>, lang: Lang) -> String {
    let u = unit(&cur.measure, lang);
    if cur.total <= 0.0 {
        return word(
            lang,
            "За этот период нет отмеченных активностей.",
            "No activity recorded in this period.",
        )
        .into();
    }
    let level = if cur.view == "goal" {
        "goal"
    } else {
        "project"
    };
    let mut top: Vec<&FlowNode> = cur.nodes.iter().filter(|n| n.kind == level).collect();
    top.sort_by(|a, b| b.value.total_cmp(&a.value));
    let mut lines = vec![format!(
        "{} {}: {} {u}.",
        word(lang, "Всего за", "Total for"),
        cur.label,
        num(cur.total)
    )];
    if let Some(t) = top.first() {
        lines.push(format!(
            "{} «{}» — {} {u} ({}%).",
            word(lang, "Больше всего ушло в", "Most went to"),
            t.label,
            num(t.value),
            pct(t.value, cur.total)
        ));
    }
    if let Some(none) = cur
        .nodes
        .iter()
        .find(|n| n.id == "project:none" || n.id == "goal:none")
    {
        lines.push(format!(
            "{} — {} {u} ({}%).",
            none.label,
            num(none.value),
            pct(none.value, cur.total)
        ));
    }
    if let Some(p) = prev {
        lines.push(format!(
            "{} ({}) — {} {u}.",
            word(lang, "В прошлый период", "The period before"),
            p.label,
            num(p.total)
        ));
    }
    lines.join(" ")
}

/// System prompt of the observation call.
pub fn observation_prompt(tone: &str, lang: Lang) -> String {
    format!(
        "You help the user reflect on where their time and activity went. From the facts you \
         are given, write two or three short observations and one question in {}. Tone — {tone}. \
         Rules: use only the given facts and numbers; do not add, change or compute any number, \
         percentage or date; no names of people; never shame or pressure; plain text, at most 5 \
         lines. Answer with the text only.",
        match lang {
            Lang::Ru => "Russian",
            Lang::En => "English",
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use lh_proto::calendar::Attendee;

    fn d(s: &str) -> Date {
        s.parse().unwrap()
    }

    fn ev(title: &str, start: &str, end: &str) -> CalendarEvent {
        CalendarEvent {
            calendar_id: "c".into(),
            account_id: "a".into(),
            calendar: "Work".into(),
            uid: title.into(),
            instance: start.into(),
            title: title.into(),
            location: None,
            start: start.into(),
            end: end.into(),
            all_day: false,
            tz: None,
            status: "confirmed".into(),
            busy: true,
            recurring: false,
            attendees: vec![],
        }
    }

    fn rule(kind: &str, value: &str, project: &str) -> MeetingRule {
        MeetingRule {
            id: format!("{kind}:{value}"),
            kind: kind.into(),
            value: value.into(),
            project: project.into(),
            created_at: "a".into(),
        }
    }

    fn projects() -> Vec<ProjectMeta> {
        vec![
            ProjectMeta {
                key: "ws:kitchen".into(),
                name: "Ремонт кухни".into(),
                area: Some("personal".into()),
                goals: vec!["g1".into()],
            },
            ProjectMeta {
                key: "ws:site".into(),
                name: "Сайт".into(),
                area: Some("work".into()),
                goals: vec![],
            },
        ]
    }

    /// reflection-flows "Periods": week, month, quarter, 12-week cycle, custom.
    #[test]
    fn periods_with_a_fixed_date() {
        let a = d("2026-12-03");
        assert_eq!(
            period_range("week", a, 0, None, None),
            Ok((d("2026-11-30"), d("2026-12-06")))
        );
        assert_eq!(
            period_range("month", a, 0, None, None),
            Ok((d("2026-12-01"), d("2026-12-31")))
        );
        assert_eq!(
            period_range("quarter", a, 0, None, None),
            Ok((d("2026-10-01"), d("2026-12-31")))
        );
        assert_eq!(
            period_range("cycle", a, 0, None, Some(d("2026-10-05"))),
            Ok((d("2026-10-05"), d("2026-12-27")))
        );
        assert_eq!(
            period_range("cycle", a, 0, None, None),
            Ok((d("2026-09-14"), d("2026-12-06")))
        );
        assert!(
            period_range(
                "custom",
                a,
                0,
                Some((d("2026-12-05"), d("2026-12-01"))),
                None
            )
            .is_err()
        );
        assert_eq!(
            previous_range("month", d("2026-03-01"), d("2026-03-31")),
            (d("2026-02-01"), d("2026-02-28"))
        );
        assert_eq!(
            previous_range("week", d("2026-11-30"), d("2026-12-06")),
            (d("2026-11-23"), d("2026-11-29"))
        );
        assert_eq!(
            period_label("week", d("2026-11-30"), d("2026-12-06"), Lang::Ru),
            "30 ноя – 6 дек 2026"
        );
        assert_eq!(
            period_label("quarter", d("2026-10-01"), d("2026-12-31"), Lang::Ru),
            "IV кв. 2026"
        );
        assert_eq!(
            period_label("month", d("2026-11-01"), d("2026-11-30"), Lang::Ru),
            "Ноябрь 2026"
        );
    }

    /// reflection-flows "Meetings are bound to projects by rules".
    #[test]
    fn meeting_rules_in_order() {
        let ps = projects();
        let rules = vec![
            rule("title", "планерка", "ws:site"),
            rule("attendee", "oleg@build.ru", "ws:kitchen"),
            rule("keyword", "релиз", "ws:site"),
            rule("tag", "дача", "tp:dacha"),
        ];
        let b = |e: &CalendarEvent| bind_meeting(e, &rules, &ps).map(|b| (b.project, b.by));
        let s = "2026-12-01T10:00:00+03:00";
        let e = "2026-12-01T11:00:00+03:00";
        assert_eq!(b(&ev("Планёрка", s, e)), Some(("ws:site".into(), "title")));
        let mut with = ev("Созвон", s, e);
        with.attendees = vec![Attendee {
            name: None,
            email: Some("Oleg@build.ru".into()),
        }];
        assert_eq!(b(&with), Some(("ws:kitchen".into(), "attendee")));
        assert_eq!(
            b(&ev("Обсудить релизы", s, e)),
            Some(("ws:site".into(), "keyword"))
        );
        assert_eq!(
            b(&ev("Поездка #дача", s, e)),
            Some(("tp:dacha".into(), "tag"))
        );
        assert_eq!(
            b(&ev("Плитка для кухни: ремонт", s, e)),
            Some(("ws:kitchen".into(), "name"))
        );
        assert_eq!(b(&ev("Кофе", s, e)), None);
        assert_eq!(
            suggest(&ev("Выбор плитки кухня", s, e), &ps),
            vec!["ws:kitchen".to_string()]
        );
    }

    fn act(kind: &'static str, project: Option<&str>, hours: f64, count: u32) -> Activity {
        Activity {
            kind,
            project: project.map(str::to_string),
            goal: None,
            hours,
            count,
        }
    }

    /// reflection-flows "Flows of a period in hours and counts".
    #[test]
    fn flows_in_hours_and_counts() {
        let ps = projects();
        let goals = BTreeMap::from([("g1".to_string(), "Кухня к НГ".to_string())]);
        let acts = vec![
            act("meetings", Some("ws:site"), 3.0, 2),
            act("tasks", Some("ws:kitchen"), 2.0, 1),
            act("tasks", Some("ws:kitchen"), 0.5, 1),
            act("meetings", None, 1.0, 1),
            act("chats", Some("ws:site"), 0.0, 4),
            act("contacts", None, 0.0, 2),
        ];
        let input = |measure, view| FlowsInput {
            period: "week",
            from: d("2026-11-30"),
            to: d("2026-12-06"),
            measure,
            view,
            activities: &acts,
            projects: &ps,
            goals: &goals,
            lang: Lang::Ru,
        };
        let h = compute(&input("hours", "activity"));
        assert_eq!(h.total, 6.5);
        let link = |f: &Flows, s: &str, t: &str| {
            f.links
                .iter()
                .find(|l| l.source == s && l.target == t)
                .map(|l| l.value)
        };
        assert_eq!(link(&h, "period", "area:work"), Some(3.0));
        assert_eq!(link(&h, "area:personal", "project:ws:kitchen"), Some(2.5));
        assert_eq!(link(&h, "project:ws:kitchen", "activity:tasks"), Some(2.5));
        assert_eq!(link(&h, "area:none", "project:none"), Some(1.0));
        assert!(
            link(&h, "project:ws:site", "activity:chats").is_none(),
            "chats have no hours"
        );
        let c = compute(&input("count", "activity"));
        assert_eq!(c.total, 11.0);
        assert_eq!(link(&c, "project:ws:site", "activity:chats"), Some(4.0));
        assert_eq!(
            c.totals
                .iter()
                .find(|t| t.kind == "contacts")
                .unwrap()
                .count,
            2
        );
        let g = compute(&input("hours", "goal"));
        assert_eq!(link(&g, "project:ws:kitchen", "goal:g1"), Some(2.5));
        assert_eq!(link(&g, "project:ws:site", "goal:none"), Some(3.0));
        let facts = observation_facts(&g, Some(&h), Some("g1"), Lang::Ru);
        assert!(facts.contains("Цель «Кухня к НГ»: 2.5 ч (38%)"), "{facts}");
        assert!(facts.contains("В эту цель: 2.5 ч (38%)"), "{facts}");
        let plain = observation_plain(&h, None, Lang::Ru);
        assert!(
            plain.contains("Больше всего ушло в «Сайт» — 3 ч (46%)"),
            "{plain}"
        );
        assert!(crate::brief::check(&plain, &facts_for(&h)).is_ok());
    }

    fn facts_for(f: &Flows) -> String {
        observation_facts(f, None, None, Lang::Ru)
    }
}
