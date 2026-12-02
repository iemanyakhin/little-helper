//! `lh route explain|status` (spec: cli-routing; change add-model-routing).

use std::process::ExitCode;

use clap::Subcommand;
use lh_client::Daemon;
use lh_proto::routing::{ExplainRequest, RouteDecision, RoutingView};

use crate::chat::report;

#[derive(Subcommand, Debug)]
pub enum RouteCommand {
    /// Which model a task would use and why (no model is called). The task is a kind (chat,
    /// code, brief, clarify, extract, temporal, review, goals, background) or free text.
    Explain {
        task: String,
        /// interactive (default), agent or background.
        #[arg(long)]
        origin: Option<String>,
        /// A project (its privacy and default model apply).
        #[arg(long)]
        project: Option<String>,
        /// A model, `auto` (default) or `class:<fast|default|deep|private>`.
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// The routing policy, spending against the budget and the latest decisions.
    Status {
        #[arg(long)]
        json: bool,
    },
}

fn json_out<T: serde::Serialize>(v: &T) {
    println!("{}", serde_json::to_string_pretty(v).expect("json"));
}

fn rule_ru(r: &str) -> &str {
    match r {
        "request" => "запрос",
        "project" => "проект",
        "task" => "задача",
        "privacy" => "приватность",
        "terms" => "условия ключа",
        "available" => "доступность",
        "budget" => "бюджет",
        "fallback" => "замена",
        r => r,
    }
}

fn print_decision(d: &RouteDecision) {
    match &d.model {
        Some(m) => println!(
            "Модель: {m}{}",
            d.class
                .as_deref()
                .map(|c| format!(" (класс {c})"))
                .unwrap_or_default()
        ),
        None => println!("Модель: нет"),
    }
    println!("Задача: {}, источник: {}", d.task, d.origin);
    for s in &d.steps {
        println!("  · {}: {}", rule_ru(&s.rule), s.detail);
    }
    if let Some(n) = &d.notice {
        println!("{n}");
    }
}

fn usd(v: f64) -> String {
    format!("${v:.4}")
}

pub async fn run(base: &str, cmd: RouteCommand) -> ExitCode {
    let d = Daemon::from_env(base);
    match cmd {
        RouteCommand::Explain {
            task,
            origin,
            project,
            model,
            json,
        } => {
            let req = ExplainRequest {
                task,
                origin,
                workspace: project,
                model,
            };
            let r: RouteDecision = match d.post("/v1/route/explain", &req).await {
                Ok(r) => r,
                Err(e) => return report(e, base),
            };
            if json {
                json_out(&r);
            } else {
                print_decision(&r);
            }
            if r.model.is_some() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        RouteCommand::Status { json } => {
            let v: RoutingView = match d.get("/v1/routing").await {
                Ok(v) => v,
                Err(e) => return report(e, base),
            };
            if json {
                json_out(&v);
                return ExitCode::SUCCESS;
            }
            if v.configured {
                println!("Политика: {}", v.file);
            } else {
                println!(
                    "Политики нет ({}): модели берутся из default_model.",
                    v.file
                );
            }
            for (c, chain) in &v.policy.classes {
                println!("  {c}: {}", chain.join(", "));
            }
            let s = &v.spend;
            let lim = |l: Option<f64>| l.map(|l| format!(" из {}", usd(l))).unwrap_or_default();
            println!(
                "Расход: сегодня {}{}, за месяц {}{}{}",
                usd(s.today_usd),
                lim(s.daily_limit_usd),
                usd(s.month_usd),
                lim(s.monthly_limit_usd),
                if s.exceeded {
                    " — лимит достигнут"
                } else {
                    ""
                }
            );
            if !s.unpriced.is_empty() {
                println!("Без цены (usage.prices): {}", s.unpriced.join(", "));
            }
            for (k, t) in &v.key_terms {
                println!("Ключ {k}: {t}");
            }
            if let Some(d) = v.recent.first() {
                println!("\nПоследнее решение ({}):", d.at.as_deref().unwrap_or(""));
                print_decision(d);
            }
            ExitCode::SUCCESS
        }
    }
}
