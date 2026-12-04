//! Diagram data computed by code (spec: chat-diagrams, "Diagram data tool"; change
//! add-chat-diagrams design §6): Gantt bars and milestones and mind map trees of a task project
//! or a goal, each with a ready Mermaid source. Pure: inputs are the stored records, today's
//! date and the time zone, so the rules are tested with a fixed date. The tool
//! ([`crate::tools::diagram`]) only loads the records.

use jiff::civil::Date;
use jiff::tz::TimeZone;
use lh_core::i18n::Lang;
use lh_proto::goals::{Goal, GoalDetail};
use lh_proto::{Project, TaskItem};
use lh_time::cal::add_days;
use serde::Serialize;

use crate::goals::{date_of, target_date};

/// Minutes in one working day of an estimate.
pub const DAY_MINUTES: u32 = 8 * 60;

/// Longest label kept in a diagram, in characters.
const LABEL_MAX: usize = 60;

/// One task bar; `end` is inclusive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Bar {
    pub id: String,
    pub title: String,
    pub section: String,
    pub start: String,
    pub end: String,
    /// `done`, `active`, `waiting`, `overdue` or `planned`.
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimate_min: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub due: Option<String>,
}

/// A dated point: a goal target or a key result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Milestone {
    pub id: String,
    pub title: String,
    pub section: String,
    pub date: String,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gantt {
    pub kind: &'static str,
    pub title: String,
    pub today: String,
    pub bars: Vec<Bar>,
    pub milestones: Vec<Milestone>,
    /// Ready Mermaid source (`gantt`).
    pub mermaid: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Node {
    pub title: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<Node>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MindMap {
    pub kind: &'static str,
    pub title: String,
    pub root: Node,
    /// Ready Mermaid source (`mindmap`).
    pub mermaid: String,
}

/// A project with its items, as the tool loads it.
pub struct ProjectItems<'a> {
    pub project: &'a Project,
    pub items: &'a [TaskItem],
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

fn date_value(s: &lh_proto::SuggestedDate) -> Option<Date> {
    target_date(s)
}

/// Whole working days of an estimate (at least one).
pub fn estimate_days(estimate_min: Option<u32>) -> i64 {
    let m = estimate_min.unwrap_or(0);
    i64::from(m.div_ceil(DAY_MINUTES).max(1))
}

/// The bar of a task: `(start, inclusive end, status)`, or `None` for items a plan does not
/// show (someday, reference, trashed).
pub fn bar_span(it: &TaskItem, today: Date, zone: &TimeZone) -> Option<(Date, Date, &'static str)> {
    // the planned start of the plan (change add-gantt) wins over «отложить до»
    let defer = it
        .planned_start
        .as_deref()
        .and_then(|s| s.parse::<Date>().ok())
        .or_else(|| it.defer_until.as_ref().and_then(date_value));
    let due = it.due.as_ref().and_then(date_value);
    match it.status.as_str() {
        "done" => {
            let end = it
                .completed_at
                .as_deref()
                .and_then(|t| date_of(t, zone))
                .or_else(|| date_of(&it.updated_at, zone))
                .unwrap_or(today);
            let start = defer
                .or_else(|| date_of(&it.created_at, zone))
                .filter(|s| *s <= end)
                .unwrap_or(end);
            Some((start, end, "done"))
        }
        "next" | "waiting" => {
            let open = if it.status == "waiting" {
                "waiting"
            } else {
                "active"
            };
            match due {
                Some(d) if d < today => Some((d, d, "overdue")),
                Some(d) => {
                    let start = defer.unwrap_or_else(|| {
                        let from_estimate = day(d, 1 - estimate_days(it.estimate_min));
                        from_estimate.max(today)
                    });
                    Some((start.min(d), d, open))
                }
                None => {
                    let start = defer.unwrap_or(today);
                    let status = if it.status == "waiting" {
                        "waiting"
                    } else {
                        "planned"
                    };
                    Some((
                        start,
                        day(start, estimate_days(it.estimate_min) - 1),
                        status,
                    ))
                }
            }
        }
        _ => None,
    }
}

/// A label without the characters Mermaid reads as syntax, on one line, at most
/// [`LABEL_MAX`] characters.
pub fn label(s: &str) -> String {
    let cleaned: String =
        s.chars()
            .map(|c| match c {
                ':' | ';' | '#' | '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '`' | '"'
                | '\\' => ' ',
                c if c.is_control() => ' ',
                c => c,
            })
            .collect();
    let one: String = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > LABEL_MAX {
        let mut t: String = one.chars().take(LABEL_MAX - 1).collect();
        t = t.trim_end().to_string();
        t.push('…');
        t
    } else if one.is_empty() {
        "—".into()
    } else {
        one
    }
}

fn bars_of(items: &[TaskItem], section: &str, today: Date, zone: &TimeZone) -> Vec<Bar> {
    let mut out: Vec<Bar> = items
        .iter()
        .filter_map(|it| {
            let (start, end, status) = bar_span(it, today, zone)?;
            Some(Bar {
                id: it.id.clone(),
                title: it.title.clone(),
                section: section.to_string(),
                start: start.to_string(),
                end: end.to_string(),
                status,
                estimate_min: it.estimate_min,
                due: it.due.as_ref().and_then(date_value).map(|d| d.to_string()),
            })
        })
        .collect();
    out.sort_by(|a, b| (&a.start, &a.end, &a.title).cmp(&(&b.start, &b.end, &b.title)));
    out
}

fn goal_target_milestone(g: &Goal, section: &str, lang: Lang) -> Option<Milestone> {
    let d = g.target.as_ref().and_then(date_value)?;
    Some(Milestone {
        id: g.id.clone(),
        title: format!("{}: {}", word(lang, "Цель", "Goal"), g.title),
        section: section.to_string(),
        date: d.to_string(),
        done: g.status == "done",
    })
}

/// Gantt of a task project; `goals` are the goals linking it (their targets are milestones).
pub fn project_gantt(
    p: &ProjectItems<'_>,
    goals: &[Goal],
    today: Date,
    zone: &TimeZone,
    lang: Lang,
) -> Gantt {
    let section = word(lang, "Задачи", "Tasks");
    let bars = bars_of(p.items, section, today, zone);
    let ms_section = word(lang, "Вехи", "Milestones");
    let mut milestones: Vec<Milestone> = goals
        .iter()
        .filter(|g| g.status != "dropped")
        .filter_map(|g| goal_target_milestone(g, ms_section, lang))
        .collect();
    milestones.sort_by(|a, b| (&a.date, &a.title).cmp(&(&b.date, &b.title)));
    let title = p.project.outcome.clone();
    let mermaid = gantt_source(&title, &bars, &milestones, lang);
    Gantt {
        kind: "gantt",
        title,
        today: today.to_string(),
        bars,
        milestones,
        mermaid,
    }
}

/// Gantt of a goal: its span, the tasks of linked projects (one section each), its next
/// action, key results as milestones (done ones on their completion date, open ones on the
/// goal target).
pub fn goal_gantt(
    d: &GoalDetail,
    projects: &[ProjectItems<'_>],
    today: Date,
    zone: &TimeZone,
    lang: Lang,
) -> Gantt {
    let g = &d.goal;
    let goal_section = word(lang, "Цель", "Goal").to_string();
    let mut bars = Vec::new();
    let start = g.start_date.parse::<Date>().ok();
    let target = g.target.as_ref().and_then(date_value);
    if let (Some(s), Some(t)) = (start, target) {
        bars.push(Bar {
            id: g.id.clone(),
            title: g.title.clone(),
            section: goal_section.clone(),
            start: s.min(t).to_string(),
            end: t.to_string(),
            status: if g.status == "done" { "done" } else { "active" },
            estimate_min: None,
            due: Some(t.to_string()),
        });
    }
    let mut seen: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
    for p in projects {
        for it in p.items {
            seen.insert(&it.id);
        }
        bars.extend(bars_of(p.items, &p.project.outcome, today, zone));
    }
    if let Some(na) = d
        .next_action
        .as_ref()
        .filter(|n| !seen.contains(n.id.as_str()))
    {
        bars.extend(bars_of(
            std::slice::from_ref(na),
            word(lang, "Следующий шаг", "Next action"),
            today,
            zone,
        ));
    }
    let kr_section = word(lang, "Ключевые результаты", "Key results");
    let mut milestones = Vec::new();
    for k in &d.key_results {
        let done_on =
            k.kr.done_at
                .as_deref()
                .and_then(|t| date_of(t, zone))
                .filter(|_| k.kr.done);
        let date = done_on.or(target);
        if let Some(date) = date {
            milestones.push(Milestone {
                id: k.kr.id.clone(),
                title: k.kr.title.clone(),
                section: kr_section.to_string(),
                date: date.to_string(),
                done: k.kr.done,
            });
        }
    }
    if let Some(m) = goal_target_milestone(g, kr_section, lang) {
        milestones.push(Milestone {
            title: word(lang, "Срок цели", "Goal target").to_string(),
            ..m
        });
    }
    let mermaid = gantt_source(&g.title, &bars, &milestones, lang);
    Gantt {
        kind: "gantt",
        title: g.title.clone(),
        today: today.to_string(),
        bars,
        milestones,
        mermaid,
    }
}

/// Mermaid `gantt` source: `dateFormat YYYY-MM-DD`, exclusive end dates, sections in order of
/// first appearance, milestones last.
pub fn gantt_source(title: &str, bars: &[Bar], milestones: &[Milestone], lang: Lang) -> String {
    let mut out = vec![
        "gantt".to_string(),
        format!("    title {}", label(title)),
        "    dateFormat YYYY-MM-DD".to_string(),
        "    axisFormat %d.%m".to_string(),
    ];
    let mut sections: Vec<&str> = Vec::new();
    for b in bars {
        if !sections.contains(&b.section.as_str()) {
            sections.push(&b.section);
        }
    }
    let mut n = 0;
    for s in &sections {
        out.push(format!("    section {}", label(s)));
        for b in bars.iter().filter(|b| b.section == *s) {
            n += 1;
            let tag = match b.status {
                "done" => "done, ",
                "active" => "active, ",
                "overdue" => "crit, ",
                _ => "",
            };
            let end = b
                .end
                .parse::<Date>()
                .map(|d| day(d, 1).to_string())
                .unwrap_or_else(|_| b.end.clone());
            out.push(format!(
                "    {} :{tag}t{n}, {}, {end}",
                label(&b.title),
                b.start
            ));
        }
    }
    if !milestones.is_empty() {
        let mut ms_sections: Vec<&str> = Vec::new();
        for m in milestones {
            if !ms_sections.contains(&m.section.as_str()) {
                ms_sections.push(&m.section);
            }
        }
        let mut k = 0;
        for s in ms_sections {
            out.push(format!("    section {}", label(s)));
            for m in milestones.iter().filter(|m| m.section == s) {
                k += 1;
                let mark = if m.done { " ✓" } else { "" };
                let done = if m.done { "done, " } else { "" };
                out.push(format!(
                    "    {}{mark} :milestone, {done}m{k}, {}, 0d",
                    label(&m.title),
                    m.date
                ));
            }
        }
    }
    if bars.is_empty() && milestones.is_empty() {
        out.push(format!("    section {}", word(lang, "Нет дат", "No dates")));
    }
    out.join("\n")
}

fn leaf(title: String) -> Node {
    Node {
        title,
        children: Vec::new(),
    }
}

fn open_tasks(items: &[TaskItem], lang: Lang) -> Vec<Node> {
    items
        .iter()
        .filter(|i| i.status == "next" || i.status == "waiting")
        .map(|i| {
            let wait = if i.status == "waiting" {
                word(lang, " (ждёт)", " (waiting)")
            } else {
                ""
            };
            leaf(format!("{}{wait}", i.title))
        })
        .collect()
}

/// Mind map of a task project: open tasks, waiting, someday, done (the last 10) and the goals
/// that link it.
pub fn project_mindmap(p: &ProjectItems<'_>, goals: &[Goal], lang: Lang) -> MindMap {
    let mut children = Vec::new();
    let group = |status: &str| -> Vec<Node> {
        p.items
            .iter()
            .filter(|i| i.status == status)
            .map(|i| leaf(i.title.clone()))
            .collect()
    };
    for (status, ru, en) in [
        ("next", "Следующие действия", "Next actions"),
        ("waiting", "Ожидание", "Waiting"),
        ("someday", "Когда-нибудь", "Someday"),
    ] {
        let c = group(status);
        if !c.is_empty() {
            children.push(Node {
                title: word(lang, ru, en).into(),
                children: c,
            });
        }
    }
    let mut done: Vec<&TaskItem> = p.items.iter().filter(|i| i.status == "done").collect();
    done.sort_by(|a, b| b.completed_at.cmp(&a.completed_at));
    if !done.is_empty() {
        children.push(Node {
            title: word(lang, "Сделано", "Done").into(),
            children: done
                .iter()
                .take(10)
                .map(|i| leaf(format!("{} ✓", i.title)))
                .collect(),
        });
    }
    let g: Vec<Node> = goals
        .iter()
        .filter(|g| g.status != "dropped")
        .map(|g| leaf(g.title.clone()))
        .collect();
    if !g.is_empty() {
        children.push(Node {
            title: word(lang, "Цели", "Goals").into(),
            children: g,
        });
    }
    let root = Node {
        title: p.project.outcome.clone(),
        children,
    };
    let mermaid = mindmap_source(&root);
    MindMap {
        kind: "mindmap",
        title: p.project.outcome.clone(),
        root,
        mermaid,
    }
}

/// Mind map of a goal: key results with percent, each linked project with its open tasks, the
/// next action.
pub fn goal_mindmap(d: &GoalDetail, projects: &[ProjectItems<'_>], lang: Lang) -> MindMap {
    let mut children = Vec::new();
    if !d.key_results.is_empty() {
        children.push(Node {
            title: word(lang, "Ключевые результаты", "Key results").into(),
            children: d
                .key_results
                .iter()
                .map(|k| {
                    let tail = if k.kr.done {
                        " ✓".to_string()
                    } else {
                        k.percent.map(|p| format!(" — {p}%")).unwrap_or_default()
                    };
                    leaf(format!("{}{tail}", k.kr.title))
                })
                .collect(),
        });
    }
    for p in projects {
        children.push(Node {
            title: p.project.outcome.clone(),
            children: open_tasks(p.items, lang),
        });
    }
    if let Some(na) = &d.next_action
        && !projects
            .iter()
            .any(|p| p.items.iter().any(|i| i.id == na.id))
    {
        children.push(Node {
            title: word(lang, "Следующий шаг", "Next action").into(),
            children: vec![leaf(na.title.clone())],
        });
    }
    let root = Node {
        title: d.goal.title.clone(),
        children,
    };
    let mermaid = mindmap_source(&root);
    MindMap {
        kind: "mindmap",
        title: d.goal.title.clone(),
        root,
        mermaid,
    }
}

/// Mermaid `mindmap` source: the root as a circle, children indented two spaces per level.
pub fn mindmap_source(root: &Node) -> String {
    fn walk(n: &Node, depth: usize, out: &mut Vec<String>) {
        for c in &n.children {
            out.push(format!("{}{}", "  ".repeat(depth), label(&c.title)));
            walk(c, depth + 1, out);
        }
    }
    let mut out = vec![
        "mindmap".to_string(),
        format!("  root(({}))", label(&root.title)),
    ];
    walk(root, 2, &mut out);
    out.join("\n")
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

    #[test]
    fn bar_rules_with_a_fixed_date() {
        let today = d("2026-12-01");
        let z = TimeZone::get("Europe/Moscow").unwrap();
        let mut done = task("a", "done");
        done.completed_at = Some("2026-11-28T21:30:00Z".into()); // 29th in Moscow
        assert_eq!(
            bar_span(&done, today, &z),
            Some((d("2026-11-20"), d("2026-11-29"), "done"))
        );
        let mut late = task("b", "next");
        late.due = Some(sd("2026-11-27"));
        assert_eq!(
            bar_span(&late, today, &z),
            Some((d("2026-11-27"), d("2026-11-27"), "overdue"))
        );
        let mut est = task("c", "next");
        est.due = Some(sd("2026-12-10"));
        est.estimate_min = Some(16 * 60);
        assert_eq!(
            bar_span(&est, today, &z),
            Some((d("2026-12-09"), d("2026-12-10"), "active"))
        );
        let mut soon = task("c2", "next");
        soon.due = Some(sd("2026-12-02"));
        soon.estimate_min = Some(40 * 60);
        assert_eq!(
            bar_span(&soon, today, &z),
            Some((d("2026-12-01"), d("2026-12-02"), "active"))
        );
        let undated = task("d", "next");
        assert_eq!(
            bar_span(&undated, today, &z),
            Some((d("2026-12-01"), d("2026-12-01"), "planned"))
        );
        let mut deferred = task("e", "waiting");
        deferred.defer_until = Some(sd("2026-12-05"));
        deferred.estimate_min = Some(9 * 60);
        assert_eq!(
            bar_span(&deferred, today, &z),
            Some((d("2026-12-05"), d("2026-12-06"), "waiting"))
        );
        for s in ["someday", "reference", "trashed"] {
            assert_eq!(bar_span(&task("x", s), today, &z), None);
        }
    }

    #[test]
    fn labels_drop_mermaid_syntax() {
        assert_eq!(label("Шаг 1: купить (молоко); #2"), "Шаг 1 купить молоко 2");
        assert_eq!(label("  \n "), "—");
        let long = "я".repeat(80);
        assert_eq!(label(&long).chars().count(), LABEL_MAX);
    }

    #[test]
    fn gantt_source_uses_exclusive_ends_and_tags() {
        let bars = vec![Bar {
            id: "a".into(),
            title: "Сдать: отчёт".into(),
            section: "Задачи".into(),
            start: "2026-12-09".into(),
            end: "2026-12-10".into(),
            status: "overdue",
            estimate_min: None,
            due: None,
        }];
        let ms = vec![Milestone {
            id: "g".into(),
            title: "Цель: X".into(),
            section: "Вехи".into(),
            date: "2027-05-01".into(),
            done: false,
        }];
        let s = gantt_source("План", &bars, &ms, Lang::Ru);
        assert_eq!(
            s,
            "gantt\n    title План\n    dateFormat YYYY-MM-DD\n    axisFormat %d.%m\n    section Задачи\n    Сдать отчёт :crit, t1, 2026-12-09, 2026-12-11\n    section Вехи\n    Цель X :milestone, m1, 2027-05-01, 0d"
        );
    }

    #[test]
    fn mindmap_source_indents_levels() {
        let root = Node {
            title: "Цель (главная)".into(),
            children: vec![Node {
                title: "Ветка".into(),
                children: vec![leaf("Лист".into())],
            }],
        };
        assert_eq!(
            mindmap_source(&root),
            "mindmap\n  root((Цель главная))\n    Ветка\n      Лист"
        );
    }
}
