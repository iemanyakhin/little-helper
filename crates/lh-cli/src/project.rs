//! `lh project new|add|list|show|open|rename|rm|link|unlink`, `lh new --template`, and
//! `lh template list|show|save` (specs: cli-projects, cli-templates). Workspace projects
//! («Проекты»); `lh projects` (plural) stays the list of task projects (outcomes).

use std::collections::BTreeMap;
use std::io::{BufRead, IsTerminal, Write};
use std::process::ExitCode;

use clap::Subcommand;
use lh_client::{Daemon, Error as Failure};
use lh_proto::workspaces::{
    AdoptPlan, AdoptRequest, CreatedWorkspace, NewWorkspace, PostCreateRequest, PostCreateResult,
    SaveTemplate, TemplateInfo, TemplateList, Workspace, WorkspaceDetail, WorkspaceList,
    WorkspacePatch,
};
use serde_json::Value;

use crate::chat::report;

#[derive(Subcommand, Debug)]
pub enum ProjectCommand {
    /// Create a project folder from a template (git repository with a first commit).
    New {
        name: String,
        /// Template: general (default), code, documents, research, a saved name, a folder
        /// path or a git URL.
        #[arg(long, short)]
        template: Option<String>,
        /// Parent folder (default: the projects.root setting, ~/Projects).
        #[arg(long = "in")]
        location: Option<String>,
        /// Template variable, repeatable: --var license=MIT.
        #[arg(long = "var", value_name = "NAME=VALUE")]
        vars: Vec<String>,
        /// Run the template's post-create commands without asking.
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        json: bool,
    },
    /// Adopt an existing folder: shows what will be added under .lh/ first; existing files
    /// are never changed.
    Add {
        path: String,
        #[arg(long)]
        name: Option<String>,
        /// Add without asking.
        #[arg(long)]
        yes: bool,
        #[arg(long)]
        json: bool,
    },
    /// Known projects.
    List {
        #[arg(long)]
        json: bool,
    },
    /// A project: folder, template, git state, memory, linked outcomes, goals, threads.
    Show {
        project: String,
        #[arg(long)]
        json: bool,
    },
    /// Print the project's folder (cd "$(lh project open X)") and record the opening.
    Open { project: String },
    /// Rename (writes only .lh/project.yaml).
    Rename { project: String, name: String },
    /// Remove from the list of projects; the folder and its files stay. Asks whether to erase
    /// the project's memory facts too (in a terminal), or give the answer as a flag.
    Rm {
        project: String,
        /// Also erase the project's memory facts (every version; `.lh/memory/` in the folder
        /// stays).
        #[arg(long, conflicts_with = "keep_memory")]
        forget_memory: bool,
        /// Keep the project's memory facts without asking.
        #[arg(long)]
        keep_memory: bool,
    },
    /// Link a task project (outcome, see `lh projects`) to the project.
    Link { project: String, outcome: String },
    /// Unlink a task project.
    Unlink { project: String, outcome: String },
    /// Write the project's memory to .lh/memory/ now.
    Sync { project: String },
}

#[derive(Subcommand, Debug)]
pub enum TemplateCommand {
    /// Built-in and saved templates.
    List {
        #[arg(long)]
        json: bool,
    },
    /// A template: variables, skills, suggested location, post-create commands, files.
    Show {
        template: String,
        #[arg(long)]
        json: bool,
    },
    /// Save a project as a template.
    Save {
        project: String,
        #[arg(long)]
        name: String,
        #[arg(long)]
        description: Option<String>,
    },
}

fn json_out<T: serde::Serialize>(v: &T) {
    println!("{}", serde_json::to_string_pretty(v).expect("json"));
}

/// Percent-encode one path segment (names may hold spaces and Cyrillic).
fn seg(s: &str) -> String {
    lh_client::encode(s)
}

/// «1 факт», «3 факта», «5 фактов».
fn facts_ru(n: usize) -> String {
    let (m10, m100) = (n % 10, n % 100);
    let w = if m10 == 1 && m100 != 11 {
        "факт"
    } else if (2..=4).contains(&m10) && !(12..=14).contains(&m100) {
        "факта"
    } else {
        "фактов"
    };
    format!("{n} {w}")
}

fn ask(question: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    print!("{question} [y/N] ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let _ = std::io::stdin().lock().read_line(&mut line);
    matches!(line.trim(), "y" | "Y" | "yes" | "д" | "да")
}

fn parse_vars(vars: &[String]) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for v in vars {
        let (k, val) = v
            .split_once('=')
            .ok_or_else(|| format!("--var {v}: expected NAME=VALUE"))?;
        out.insert(k.trim().to_string(), val.to_string());
    }
    Ok(out)
}

fn workspace_line(w: &Workspace) -> String {
    let st = match w.status.as_str() {
        "ok" => String::new(),
        s => format!("  [{s}]"),
    };
    format!(
        "{}  {}  ({}){st}  [{}]",
        w.name,
        w.path,
        w.template.as_deref().unwrap_or("—"),
        w.id
    )
}

#[allow(clippy::too_many_arguments)]
pub async fn new(
    base: &str,
    name: String,
    template: Option<String>,
    location: Option<String>,
    vars: Vec<String>,
    yes: bool,
    json: bool,
) -> ExitCode {
    let d = Daemon::from_env(base);
    let variables = match parse_vars(&vars) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    let req = NewWorkspace {
        name,
        template,
        location,
        folder: None,
        variables,
        approve_post_create: yes,
    };
    let c: CreatedWorkspace = match d.post("/v1/workspaces", &req).await {
        Ok(c) => c,
        Err(e) => return report(e, base),
    };
    let mut ran = c.ran.clone();
    let mut pending = c.post_create.clone();
    if !pending.is_empty() && !json && std::io::stdin().is_terminal() {
        println!(
            "Шаблон предлагает выполнить после создания:\n  {}",
            pending.join("\n  ")
        );
        let go = ask("Выполнить?");
        let r: Result<PostCreateResult, Failure> = d
            .post(
                &format!("/v1/workspaces/{}/post-create", seg(&c.workspace.id)),
                &PostCreateRequest { approve: go },
            )
            .await;
        match r {
            Ok(r) => {
                ran = r.ran;
                pending.clear();
            }
            Err(e) => return report(e, base),
        }
    }
    if json {
        json_out(&c);
        return ExitCode::SUCCESS;
    }
    println!("Проект «{}» создан: {}", c.workspace.name, c.workspace.path);
    println!(
        "Файлы: {}",
        c.files
            .iter()
            .filter(|f| !f.starts_with(".lh/"))
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    );
    if c.committed {
        println!("git: первый коммит сделан");
    }
    for r in &ran {
        println!("{} {}", if r.ok { "✓" } else { "✗" }, r.command);
    }
    if !pending.is_empty() {
        println!(
            "Ждут подтверждения: {} (выполнить: lh project new … --yes или кнопка в приложении)",
            pending.join("; ")
        );
    }
    ExitCode::SUCCESS
}

pub async fn run(base: &str, cmd: ProjectCommand) -> ExitCode {
    let d = Daemon::from_env(base);
    match cmd {
        ProjectCommand::New {
            name,
            template,
            location,
            vars,
            yes,
            json,
        } => new(base, name, template, location, vars, yes, json).await,
        ProjectCommand::Add {
            path,
            name,
            yes,
            json,
        } => {
            let abs = std::path::Path::new(&path);
            let path = if abs.is_relative() && !path.starts_with('~') {
                std::env::current_dir()
                    .map(|c| c.join(abs).display().to_string())
                    .unwrap_or(path)
            } else {
                path
            };
            let req = AdoptRequest {
                path,
                name,
                confirm: false,
            };
            let plan: AdoptPlan = match d.post("/v1/workspaces/adopt", &req).await {
                Ok(p) => p,
                Err(e) => return report(e, base),
            };
            if !yes {
                if json {
                    json_out(&plan);
                } else {
                    println!("Папка: {}", plan.path);
                    println!("Имя проекта: {}", plan.name);
                    if plan.existing {
                        println!("В папке уже есть .lh/project.yaml: проект вернётся со своим id.");
                    }
                    if plan.writes.is_empty() {
                        println!("Добавлять ничего не нужно.");
                    } else {
                        println!("Будут добавлены: {}", plan.writes.join(", "));
                    }
                    if plan.facts_to_import > 0 {
                        println!(
                            "Фактов памяти проекта к восстановлению: {}",
                            plan.facts_to_import
                        );
                    }
                    println!("Файлы проекта не меняются, git не трогается.");
                }
                if !ask("Добавить проект?") {
                    if !json {
                        println!("Ничего не сделано (добавить без вопроса: --yes).");
                    }
                    return ExitCode::SUCCESS;
                }
            }
            let req = AdoptRequest {
                confirm: true,
                ..req
            };
            match d.post::<AdoptPlan>("/v1/workspaces/adopt", &req).await {
                Ok(p) if json => {
                    json_out(&p);
                    ExitCode::SUCCESS
                }
                Ok(p) => {
                    println!("Проект «{}» добавлен: {}", p.name, p.path);
                    ExitCode::SUCCESS
                }
                Err(e) => report(e, base),
            }
        }
        ProjectCommand::List { json } => match d.get::<WorkspaceList>("/v1/workspaces").await {
            Ok(l) if json => {
                json_out(&l);
                ExitCode::SUCCESS
            }
            Ok(l) => {
                if l.workspaces.is_empty() {
                    println!("Проектов нет. Создать: lh project new <имя> --template documents");
                }
                for w in &l.workspaces {
                    println!("{}", workspace_line(w));
                }
                ExitCode::SUCCESS
            }
            Err(e) => report(e, base),
        },
        ProjectCommand::Show { project, json } => {
            match d
                .get::<WorkspaceDetail>(&format!("/v1/workspaces/{}", seg(&project)))
                .await
            {
                Ok(w) if json => {
                    json_out(&w);
                    ExitCode::SUCCESS
                }
                Ok(w) => {
                    show(&w);
                    ExitCode::SUCCESS
                }
                Err(e) => report(e, base),
            }
        }
        ProjectCommand::Open { project } => {
            match d
                .post::<Workspace>(
                    &format!("/v1/workspaces/{}/open", seg(&project)),
                    &serde_json::json!({}),
                )
                .await
            {
                Ok(w) => {
                    println!("{}", w.path);
                    ExitCode::SUCCESS
                }
                Err(e) => report(e, base),
            }
        }
        ProjectCommand::Rename { project, name } => {
            match d
                .patch::<Workspace>(
                    &format!("/v1/workspaces/{}", seg(&project)),
                    &WorkspacePatch { name: Some(name) },
                )
                .await
            {
                Ok(w) => {
                    println!("Переименован: {}", w.name);
                    ExitCode::SUCCESS
                }
                Err(e) => report(e, base),
            }
        }
        ProjectCommand::Rm {
            project,
            forget_memory,
            keep_memory,
        } => {
            let detail: WorkspaceDetail =
                match d.get(&format!("/v1/workspaces/{}", seg(&project))).await {
                    Ok(x) => x,
                    Err(e) => return report(e, base),
                };
            let n = detail.facts.len();
            let forget = forget_memory
                || (!keep_memory
                    && n > 0
                    && ask(&format!(
                        "Стереть и память проекта ({})? Иначе факты останутся в «Памяти».",
                        facts_ru(n)
                    )));
            let path = format!(
                "/v1/workspaces/{}{}",
                seg(&detail.workspace.id),
                if forget { "?forget_memory=true" } else { "" }
            );
            match d
                .delete::<lh_proto::workspaces::WorkspaceRemoved>(&path)
                .await
            {
                Ok(r) => {
                    println!(
                        "«{}» убран из списка проектов. Папка и файлы остались: {}",
                        detail.workspace.name, detail.workspace.path
                    );
                    if forget {
                        println!("Память проекта стёрта: {}.", facts_ru(r.forgotten_facts));
                    } else if n > 0 {
                        println!("Память проекта осталась ({}): lh memory list.", facts_ru(n));
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => report(e, base),
            }
        }
        ProjectCommand::Link { project, outcome } => link(&d, base, &project, &outcome, true).await,
        ProjectCommand::Unlink { project, outcome } => {
            link(&d, base, &project, &outcome, false).await
        }
        ProjectCommand::Sync { project } => {
            match d
                .post::<Value>(
                    &format!("/v1/workspaces/{}/memory/export", seg(&project)),
                    &serde_json::json!({}),
                )
                .await
            {
                Ok(v) => {
                    println!(
                        "Память проекта записана в .lh/memory/: фактов {}, приватных не записано {}",
                        v["facts"], v["private_excluded"]
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => report(e, base),
            }
        }
    }
}

async fn link(d: &Daemon, base: &str, project: &str, outcome: &str, on: bool) -> ExitCode {
    let path = format!("/v1/workspaces/{}/outcomes/{}", seg(project), seg(outcome));
    let r = if on {
        d.put::<Value>(&path, &serde_json::json!({})).await
    } else {
        d.delete::<Value>(&path).await
    };
    match r {
        Ok(_) => {
            println!(
                "{}",
                if on {
                    "Связано."
                } else {
                    "Связь снята."
                }
            );
            ExitCode::SUCCESS
        }
        Err(e) => report(e, base),
    }
}

fn show(w: &WorkspaceDetail) {
    let p = &w.workspace;
    println!("{}  [{}]", p.name, p.id);
    println!("Папка: {}", p.path);
    if p.status != "ok" {
        println!(
            "Состояние: {} (папка или .lh/project.yaml не на месте)",
            p.status
        );
    }
    println!("Шаблон: {}", p.template.as_deref().unwrap_or("—"));
    println!("Память: {}", p.memory_scope);
    if w.git.repo {
        println!(
            "git: {}{}{}",
            w.git.branch.as_deref().unwrap_or("?"),
            if w.git.clean {
                ", чисто".to_string()
            } else {
                format!(", изменений: {}", w.git.changed)
            },
            w.git
                .remote
                .as_ref()
                .map(|r| format!(", remote {r}"))
                .unwrap_or_default()
        );
    } else {
        println!("git: нет репозитория");
    }
    if !w.post_create.is_empty() {
        println!("Ждут подтверждения: {}", w.post_create.join("; "));
    }
    if !w.facts.is_empty() {
        println!("Факты проекта:");
        for f in &w.facts {
            println!(
                "  - {}{}",
                f.text,
                if f.private {
                    " (приватный)"
                } else {
                    ""
                }
            );
        }
    }
    if !w.outcomes.is_empty() {
        println!("Результаты:");
        for o in &w.outcomes {
            println!("  {}  [{}]", o.project.outcome, o.project.id);
            for a in &o.open_actions {
                println!("    - {}", a.title);
            }
        }
    }
    if !w.goals.is_empty() {
        println!("Цели:");
        for g in &w.goals {
            println!("  {} ({})", g.title, g.status);
        }
    }
    if !w.threads.is_empty() {
        println!("Разговоры:");
        for t in &w.threads {
            println!(
                "  {}  [{}]",
                t.title.as_deref().unwrap_or("без названия"),
                t.id
            );
        }
    }
}

pub async fn template(base: &str, cmd: TemplateCommand) -> ExitCode {
    let d = Daemon::from_env(base);
    match cmd {
        TemplateCommand::List { json } => match d.get::<TemplateList>("/v1/templates").await {
            Ok(l) if json => {
                json_out(&l);
                ExitCode::SUCCESS
            }
            Ok(l) => {
                for t in &l.templates {
                    println!("{}  ({})  {}", t.name, t.source, t.description);
                }
                println!("Новые проекты создаются в {}", l.projects_root);
                ExitCode::SUCCESS
            }
            Err(e) => report(e, base),
        },
        TemplateCommand::Show { template, json } => {
            match d
                .get::<TemplateInfo>(&format!("/v1/templates/{}", seg(&template)))
                .await
            {
                Ok(t) if json => {
                    json_out(&t);
                    ExitCode::SUCCESS
                }
                Ok(t) => {
                    println!("{} ({}): {}", t.name, t.source, t.description);
                    for v in &t.variables {
                        println!(
                            "  переменная {}{}{}",
                            v.name,
                            v.prompt
                                .as_ref()
                                .map(|p| format!(" — {p}"))
                                .unwrap_or_default(),
                            v.default
                                .as_ref()
                                .map(|d| format!(" (по умолчанию «{d}»)"))
                                .unwrap_or_default()
                        );
                    }
                    if !t.skills.is_empty() {
                        println!("  навыки: {}", t.skills.join(", "));
                    }
                    if let Some(s) = &t.suggested_location {
                        println!("  предлагаемое место: {s}");
                    }
                    for c in &t.post_create {
                        println!("  после создания (с подтверждением): {c}");
                    }
                    println!("  файлы: {}", t.files.join(", "));
                    ExitCode::SUCCESS
                }
                Err(e) => report(e, base),
            }
        }
        TemplateCommand::Save {
            project,
            name,
            description,
        } => {
            let w: WorkspaceDetail = match d.get(&format!("/v1/workspaces/{}", seg(&project))).await
            {
                Ok(w) => w,
                Err(e) => return report(e, base),
            };
            let req = SaveTemplate {
                workspace_id: w.workspace.id,
                name,
                description,
            };
            match d.post::<TemplateInfo>("/v1/templates", &req).await {
                Ok(t) => {
                    println!("Шаблон «{}» сохранён ({} файлов)", t.name, t.files.len());
                    ExitCode::SUCCESS
                }
                Err(e) => report(e, base),
            }
        }
    }
}
