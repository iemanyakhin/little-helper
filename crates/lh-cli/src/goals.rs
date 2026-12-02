//! `lh goals list|show|add|checkin|analyze|accept|reject|reflect|delete` (spec: cli-goals).

use crate::lang::t;
use lh_core::tr;
use std::process::ExitCode;

use clap::Subcommand;
use lh_client::Daemon;
use lh_proto::goals::{
    AcceptAnalysis, Analysis, AnalyzeRequest, GoalDetail, GoalSummary, KeyResultProgress,
    NewCheckIn, NewGoal, NewKeyResult, NewReflection, QuestionAnswer,
};

use crate::chat::report;

#[derive(Subcommand, Debug)]
pub enum GoalsCommand {
    /// Goals with progress computed by the daemon.
    List {
        /// Every status (default: active).
        #[arg(long)]
        all: bool,
        #[arg(long)]
        json: bool,
    },
    /// One goal: key results, next action, last proposal, reflections.
    Show {
        id: String,
        #[arg(long)]
        json: bool,
    },
    /// Add a goal.
    Add {
        /// The goal (words are joined with spaces).
        title: Vec<String>,
        /// project_planning (default), smart, okr, woop, twelve_week.
        #[arg(long, short = 'f')]
        framework: Option<String>,
        /// life, year (default), quarter, project.
        #[arg(long)]
        level: Option<String>,
        /// personal (default) or work.
        #[arg(long)]
        area: Option<String>,
        /// Why it matters.
        #[arg(long)]
        why: Option<String>,
        /// Target date: ISO date or a phrase («к маю»).
        #[arg(long)]
        target: Option<String>,
        /// Metric key result "title:start:target[:unit]" (repeatable).
        #[arg(long = "metric")]
        metrics: Vec<String>,
        /// Milestone key result (repeatable).
        #[arg(long = "milestone")]
        milestones: Vec<String>,
        #[arg(long)]
        json: bool,
    },
    /// Record progress: a metric value or `done` for a milestone.
    Checkin {
        id: String,
        /// New value, or `done` / `undone`.
        value: String,
        /// Key result id or title (when the goal has several).
        #[arg(long)]
        kr: Option<String>,
        /// When: ISO date or a phrase (default today).
        #[arg(long)]
        date: Option<String>,
        #[arg(long)]
        note: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Analyse the goal with its framework (one model call); prints the proposal.
    Analyze {
        id: String,
        /// Model address (default: clarify model, else default_model).
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Accept the pending proposal (key results, plans, next action).
    Accept {
        id: String,
        #[arg(long)]
        analysis: Option<String>,
        /// Take the refined wording as the new title.
        #[arg(long)]
        refined_title: bool,
        /// Do not create the next action.
        #[arg(long)]
        no_action: bool,
        #[arg(long)]
        json: bool,
    },
    /// Reject the pending proposal.
    Reject {
        id: String,
        #[arg(long)]
        analysis: Option<String>,
    },
    /// Record a reflection: answers in the order of the goal's questions (see `show`).
    Reflect {
        id: String,
        /// An answer (repeatable, in question order).
        #[arg(long = "answer", short = 'a')]
        answers: Vec<String>,
        /// Skip the model summary.
        #[arg(long)]
        no_summary: bool,
        #[arg(long)]
        json: bool,
    },
    /// Delete a goal (its tasks and projects stay).
    Delete { id: String },
}

fn bar(p: Option<u32>) -> String {
    match p {
        None => "  —  ".into(),
        Some(p) => {
            let n = (p as usize).div_ceil(10).min(10);
            format!("[{}{}] {p:>3}%", "#".repeat(n), ".".repeat(10 - n))
        }
    }
}

fn schedule(s: &str) -> &str {
    match s {
        "on_track" => "в графике",
        "behind" => "отстаёт",
        "no_target" => "без срока",
        _ => "",
    }
}

fn trend(t: Option<&str>) -> &str {
    match t {
        Some("up") => "↑",
        Some("down") => "↓",
        Some("flat") => "→",
        _ => "",
    }
}

fn fmt(v: Option<f64>) -> String {
    match v {
        None => "—".into(),
        Some(v) if v.fract() == 0.0 => format!("{}", v as i64),
        Some(v) => format!("{v:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .replace('.', ","),
    }
}

fn kr_line(k: &KeyResultProgress) -> String {
    let unit =
        k.kr.unit
            .as_deref()
            .map(|u| format!(" {u}"))
            .unwrap_or_default();
    let value = if k.kr.kind == "metric" {
        format!("{} / {}{unit}", fmt(k.kr.current), fmt(k.kr.target))
    } else if k.kr.done {
        "готово".into()
    } else {
        "не готово".into()
    };
    format!(
        "  {} {}  {value} {}",
        bar(k.percent),
        k.kr.title,
        trend(k.trend.as_deref())
    )
}

fn summary_lines(s: &GoalSummary) -> Vec<String> {
    let g = &s.goal;
    let p = &s.progress;
    let mut head = format!("{}  {}", bar(p.percent), g.title);
    let mut flags = Vec::new();
    if g.status != "active" {
        flags.push(g.status.clone());
    }
    let sch = schedule(&p.schedule);
    if !sch.is_empty() {
        let plan = p
            .expected_percent
            .map(|e| format!(" (план {e}%)"))
            .unwrap_or_default();
        flags.push(format!("{sch}{plan}"));
    }
    if !trend(p.trend.as_deref()).is_empty() {
        flags.push(format!("тренд {}", trend(p.trend.as_deref())));
    }
    if p.stalled {
        flags.push(format!("без движения {} дн.", p.days_without_movement));
    }
    if p.needs_next_action {
        flags.push("нет следующего действия".into());
    }
    if p.reflection_due {
        flags.push("пора рефлексии".into());
    }
    if !flags.is_empty() {
        head.push_str(&format!("  · {}", flags.join(" · ")));
    }
    let mut out = vec![head];
    let target = g
        .target
        .as_ref()
        .and_then(|t| t.display.clone().or(t.value.clone()))
        .map(|t| format!(" · до {t}"))
        .unwrap_or_default();
    out.push(format!(
        "  {} · {}{target} · {}",
        s.framework_title, g.level, g.id
    ));
    if let Some(a) = &s.next_action {
        out.push(format!("  следующее: {}", a.title));
    }
    out
}

fn print_detail(d: &GoalDetail) {
    let s = GoalSummary {
        goal: d.goal.clone(),
        framework_title: d.framework_title.clone(),
        progress: d.progress.clone(),
        key_results: d.key_results.clone(),
        next_action: d.next_action.clone(),
    };
    for l in summary_lines(&s) {
        println!("{l}");
    }
    if let Some(w) = &d.goal.why {
        println!("  зачем: {w}");
    }
    if !d.key_results.is_empty() {
        println!("Ключевые результаты:");
        for k in &d.key_results {
            println!("{}", kr_line(k));
        }
    }
    for p in &d.goal.if_then {
        println!("Если {} — то {}", p.when, p.then);
    }
    if let Some(n) = &d.progress.next_reflection {
        println!("Рефлексия: {n} ({})", d.progress.review_rrule);
    }
    if !d.reflection_questions.is_empty() {
        println!("Вопросы рефлексии:");
        for (i, q) in d.reflection_questions.iter().enumerate() {
            println!("  {}. {q}", i + 1);
        }
    }
    if let Some(a) = d.analyses.iter().find(|a| a.status == "pending") {
        println!(
            "Предложение анализа ждёт решения ({}): lh goals accept {}",
            a.id, d.goal.id
        );
    }
    for r in d.reflections.iter().take(3) {
        println!(
            "Рефлексия {}: {}",
            r.date,
            r.summary.as_deref().unwrap_or("(без резюме)")
        );
    }
}

fn print_analysis(a: &Analysis) {
    let p = &a.proposal;
    println!("Предложение ({}, {}):", a.model, a.id);
    if let Some(t) = &p.refined_title {
        println!("Формулировка: {t}");
    }
    for t in &p.alternatives {
        println!("  или: {t}");
    }
    if let Some(t) = &p.target {
        println!(
            "Срок: {} («{}»)",
            t.display.clone().or(t.value.clone()).unwrap_or_default(),
            t.text
        );
    }
    if !p.key_results.is_empty() {
        println!("Ключевые результаты:");
        for k in &p.key_results {
            if k.kind == "metric" {
                println!(
                    "  - {}: {} → {} {}",
                    k.title,
                    fmt(k.start),
                    fmt(k.target),
                    k.unit.as_deref().unwrap_or("")
                );
            } else {
                println!("  - веха: {}", k.title);
            }
        }
    }
    for o in &p.obstacles {
        println!("Препятствие: {o}");
    }
    for x in &p.if_then {
        println!("Если {} — то {}", x.when, x.then);
    }
    for c in &p.checks {
        println!(
            "  {} {}{}",
            if c.ok { "✓" } else { "✗" },
            c.id,
            c.note
                .as_deref()
                .map(|n| format!(": {n}"))
                .unwrap_or_default()
        );
    }
    if let Some(n) = &p.next_action {
        let due = n
            .due
            .as_ref()
            .and_then(|d| d.display.clone().or(d.value.clone()))
            .map(|d| format!(", срок {d}"))
            .unwrap_or_default();
        let ctx = n
            .context
            .as_deref()
            .map(|c| format!(" {c}"))
            .unwrap_or_default();
        let est = n
            .estimate_min
            .map(|m| format!(", ~{m} мин"))
            .unwrap_or_default();
        println!("Следующее действие: {}{ctx}{est}{due}", n.title);
    }
    for q in &p.questions {
        println!("Вопрос: {q}");
    }
    for w in &a.warnings {
        println!("Внимание: {w}");
    }
}

fn json<T: serde::Serialize>(v: &T) {
    println!("{}", serde_json::to_string_pretty(v).expect("json"));
}

fn parse_metric(s: &str) -> Result<NewKeyResult, String> {
    let parts: Vec<&str> = s.split(':').collect();
    let num = |x: &str| {
        x.trim()
            .replace(',', ".")
            .parse::<f64>()
            .map_err(|_| format!("bad number `{x}` in --metric `{s}`"))
    };
    match parts.as_slice() {
        [title, start, target] | [title, start, target, _] => Ok(NewKeyResult {
            title: title.trim().to_string(),
            kind: Some("metric".into()),
            start: Some(num(start)?),
            target: Some(num(target)?),
            unit: parts
                .get(3)
                .map(|u| u.trim().to_string())
                .filter(|u| !u.is_empty()),
            current: None,
        }),
        _ => Err(format!(
            "--metric `{s}`: expected title:start:target[:unit]"
        )),
    }
}

pub async fn run(base: &str, cmd: GoalsCommand) -> ExitCode {
    let d = Daemon::from_env(base);
    let lang = crate::lang::get(&d).await;
    let r = match cmd {
        GoalsCommand::List { all, json: j } => {
            d.goals(if all { "all" } else { "active" }).await.map(|l| {
                if j {
                    json(&l);
                } else if l.goals.is_empty() {
                    println!("{}", t(lang, "cli.goals.none"));
                } else {
                    for s in &l.goals {
                        for line in summary_lines(s) {
                            println!("{line}");
                        }
                    }
                }
            })
        }
        GoalsCommand::Show { id, json: j } => d
            .goal(&id)
            .await
            .map(|g| if j { json(&g) } else { print_detail(&g) }),
        GoalsCommand::Add {
            title,
            framework,
            level,
            area,
            why,
            target,
            metrics,
            milestones,
            json: j,
        } => {
            let mut krs = Vec::new();
            for m in &metrics {
                match parse_metric(m) {
                    Ok(k) => krs.push(k),
                    Err(e) => {
                        eprintln!("error: {e}");
                        return ExitCode::from(2);
                    }
                }
            }
            krs.extend(milestones.iter().map(|m| NewKeyResult {
                title: m.clone(),
                kind: Some("milestone".into()),
                ..NewKeyResult::default()
            }));
            let g = NewGoal {
                title: title.join(" "),
                framework,
                level,
                area,
                why,
                target,
                key_results: krs,
                ..NewGoal::default()
            };
            d.create_goal(&g).await.map(|g| {
                if j {
                    json(&g)
                } else {
                    println!("{}", tr!(lang, "cli.goals.added", id = g.goal.id));
                    print_detail(&g);
                }
            })
        }
        GoalsCommand::Checkin {
            id,
            value,
            kr,
            date,
            note,
            json: j,
        } => {
            let (v, done) = match value.trim() {
                "done" | "готово" => (None, Some(true)),
                "undone" => (None, Some(false)),
                x => match x.replace(',', ".").parse::<f64>() {
                    Ok(n) => (Some(n), None),
                    Err(_) => {
                        eprintln!("error: {}", tr!(lang, "cli.goals.bad_value", value = x));
                        return ExitCode::from(2);
                    }
                },
            };
            let c = NewCheckIn {
                kr,
                value: v,
                done,
                date,
                note,
            };
            d.goal_checkin(&id, &c)
                .await
                .map(|o| if j { json(&o) } else { print_detail(&o.detail) })
        }
        GoalsCommand::Analyze { id, model, json: j } => d
            .analyze_goal(&id, &AnalyzeRequest { model })
            .await
            .map(|a| {
                if j {
                    json(&a)
                } else {
                    print_analysis(&a);
                    println!("\n{}", tr!(lang, "cli.goals.accept_hint", id = id));
                }
            }),
        GoalsCommand::Accept {
            id,
            analysis,
            refined_title,
            no_action,
            json: j,
        } => {
            let a = AcceptAnalysis {
                use_refined_title: refined_title,
                skip_next_action: no_action,
                ..AcceptAnalysis::default()
            };
            d.accept_analysis(&id, analysis.as_deref(), &a)
                .await
                .map(|g| {
                    if j {
                        json(&g)
                    } else {
                        println!("{}", t(lang, "cli.goals.accepted"));
                        print_detail(&g);
                    }
                })
        }
        GoalsCommand::Reject { id, analysis } => d
            .reject_analysis(&id, analysis.as_deref())
            .await
            .map(|_| println!("{}", t(lang, "cli.goals.rejected"))),
        GoalsCommand::Reflect {
            id,
            answers,
            no_summary,
            json: j,
        } => {
            let g = match d.goal(&id).await {
                Ok(g) => g,
                Err(e) => return report(e, d.base()),
            };
            if answers.is_empty() {
                println!("{}", t(lang, "cli.goals.questions"));
                for (i, q) in g.reflection_questions.iter().enumerate() {
                    println!("  {}. {q}", i + 1);
                }
                println!("{}", tr!(lang, "cli.goals.answer_hint", id = id));
                return ExitCode::SUCCESS;
            }
            let qa = answers
                .iter()
                .enumerate()
                .map(|(i, a)| QuestionAnswer {
                    question: g
                        .reflection_questions
                        .get(i)
                        .cloned()
                        .unwrap_or_else(|| "Заметка".into()),
                    answer: a.clone(),
                })
                .collect();
            let r = NewReflection {
                answers: qa,
                summarize: Some(!no_summary),
                ..NewReflection::default()
            };
            d.reflect_goal(&id, &r).await.map(|o| {
                if j {
                    json(&o)
                } else {
                    println!(
                        "{}",
                        tr!(
                            lang,
                            "cli.goals.reflection_saved",
                            date = o.reflection.date,
                            summary = o.reflection.summary.as_deref().unwrap_or("")
                        )
                        .trim_end()
                    );
                    for w in &o.reflection.warnings {
                        println!("Внимание: {w}");
                    }
                    if let Some(n) = &o.detail.progress.next_reflection {
                        println!("{}", tr!(lang, "cli.goals.next_reflection", date = n));
                    }
                }
            })
        }
        GoalsCommand::Delete { id } => d
            .delete_goal(&id)
            .await
            .map(|x| println!("{}", tr!(lang, "cli.goals.deleted", id = x.id))),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => report(e, d.base()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metric_argument() {
        let k = parse_metric("Длинная пробежка:0:21,1:км").unwrap();
        assert_eq!(
            (k.start, k.target, k.unit.as_deref()),
            (Some(0.0), Some(21.1), Some("км"))
        );
        assert!(parse_metric("x:1").is_err());
        assert_eq!(bar(Some(57)), "[######....]  57%");
    }
}
