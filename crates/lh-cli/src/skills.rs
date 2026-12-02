//! `lh skills list|add|rm|show` (spec: cli-skills; change add-skills-registry).

use std::process::ExitCode;
use std::time::Duration;

use clap::Subcommand;
use lh_client::Daemon;
use lh_proto::skills::{
    ImportReport, ImportSkills, SkillDetail, SkillInfo, SkillList, SkillRemoved,
};

use crate::chat::report;

/// How long an import (a git clone) may take.
const IMPORT_TIMEOUT: Duration = Duration::from_secs(300);

#[derive(Subcommand, Debug)]
pub enum SkillsCommand {
    /// Installed skills (and a project's own with --project), plus import sources.
    List {
        /// Include the skills of this project (.lh/skills/).
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Import skills: a folder, `claude` (~/.claude/skills), `codex` (~/.codex/skills),
    /// `hermes`, or a git repository (https://…, git@…, github:owner/repo[/folder],
    /// URL#folder).
    Add {
        source: String,
        /// Import only these skills (repeatable).
        #[arg(long = "skill", value_name = "NAME")]
        only: Vec<String>,
        /// Replace installed skills with the same name.
        #[arg(long)]
        force: bool,
        #[arg(long)]
        json: bool,
    },
    /// Delete an installed skill.
    Rm { name: String },
    /// A skill's description, files and instructions.
    Show {
        name: String,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        json: bool,
    },
}

fn json_out<T: serde::Serialize>(v: &T) {
    println!("{}", serde_json::to_string_pretty(v).expect("json"));
}

fn scope_q(project: &Option<String>) -> String {
    match project {
        Some(p) => format!("?workspace={}", lh_client::encode(p)),
        None => String::new(),
    }
}

fn line(s: &SkillInfo) -> String {
    let mut tags = Vec::new();
    if s.scope == "project" {
        tags.push("проект".to_string());
    }
    if s.has_scripts {
        tags.push("скрипты".to_string());
    }
    if let Some(o) = &s.origin {
        tags.push(o.kind.clone());
    }
    let tags = if tags.is_empty() {
        String::new()
    } else {
        format!("  [{}]", tags.join(", "))
    };
    let mut d: String = s
        .description
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if d.chars().count() > 100 {
        d = d.chars().take(99).collect::<String>() + "…";
    }
    format!("{}{tags}\n    {d}", s.name)
}

pub async fn run(base: &str, cmd: SkillsCommand) -> ExitCode {
    let d = Daemon::from_env(base);
    match cmd {
        SkillsCommand::List { project, json } => {
            let l: SkillList = match d.get(&format!("/v1/skills{}", scope_q(&project))).await {
                Ok(l) => l,
                Err(e) => return report(e, base),
            };
            if json {
                json_out(&l);
                return ExitCode::SUCCESS;
            }
            if l.skills.is_empty() {
                println!(
                    "Навыков нет. Добавить: lh skills add claude | codex | <папка> | <git URL>"
                );
            }
            for s in &l.skills {
                println!("{}", line(s));
            }
            for p in &l.problems {
                println!("! {}: {}", p.path, p.reason);
            }
            let avail: Vec<String> = l
                .sources
                .iter()
                .filter(|s| s.available)
                .map(|s| match s.skills {
                    Some(n) => format!("{} ({}: {n})", s.id, s.location),
                    None => s.id.clone(),
                })
                .collect();
            if !avail.is_empty() {
                println!("\nИсточники для lh skills add: {}", avail.join(", "));
            }
            ExitCode::SUCCESS
        }
        SkillsCommand::Add {
            source,
            only,
            force,
            json,
        } => {
            let req = ImportSkills {
                source,
                only,
                force,
            };
            let r: ImportReport = match d
                .post_with_timeout("/v1/skills", &req, IMPORT_TIMEOUT)
                .await
            {
                Ok(r) => r,
                Err(e) => return report(e, base),
            };
            if json {
                json_out(&r);
                return ExitCode::SUCCESS;
            }
            if r.installed.is_empty() {
                println!("Ничего не добавлено.");
            } else {
                println!("Добавлены навыки:");
                for s in &r.installed {
                    println!("  {}", line(s));
                }
            }
            for p in &r.skipped {
                let n = p.name.as_deref().unwrap_or(&p.path);
                println!("  пропущен {n}: {}", p.reason);
            }
            if r.installed.iter().any(|s| s.has_scripts) {
                println!(
                    "Навыки со скриптами: скрипты запускаются только через shell с вашим подтверждением."
                );
            }
            if r.installed.is_empty() && !r.skipped.is_empty() {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            }
        }
        SkillsCommand::Rm { name } => {
            match d
                .delete::<SkillRemoved>(&format!("/v1/skills/{}", lh_client::encode(&name)))
                .await
            {
                Ok(r) => {
                    println!("Навык {} удалён ({}).", r.name, r.path);
                    ExitCode::SUCCESS
                }
                Err(e) => report(e, base),
            }
        }
        SkillsCommand::Show {
            name,
            project,
            json,
        } => {
            let s: SkillDetail = match d
                .get(&format!(
                    "/v1/skills/{}{}",
                    lh_client::encode(&name),
                    scope_q(&project)
                ))
                .await
            {
                Ok(s) => s,
                Err(e) => return report(e, base),
            };
            if json {
                json_out(&s);
                return ExitCode::SUCCESS;
            }
            let i = &s.skill;
            println!("{}  ({})", i.name, i.path);
            println!("{}", i.description);
            if let Some(o) = &i.origin {
                let commit = o
                    .commit
                    .as_deref()
                    .map(|c| format!(" @ {}", &c[..c.len().min(12)]))
                    .unwrap_or_default();
                println!("Источник: {}{commit}, {}", o.source, o.imported_at);
            }
            if !i.allowed_tools.is_empty() {
                println!("allowed-tools: {}", i.allowed_tools.join(" "));
            }
            for w in &i.warnings {
                println!("! {w}");
            }
            println!("Файлы: {}", s.file_list.join(", "));
            println!("\n{}", s.body.trim_end());
            ExitCode::SUCCESS
        }
    }
}
