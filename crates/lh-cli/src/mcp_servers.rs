//! `lh mcp add|list|rm|tools` (spec: cli-mcp-client; change add-mcp-client): MCP servers whose
//! tools the agent uses. `lh mcp serve|log|install` (the memory server) live in `mcp.rs`.

use std::collections::BTreeMap;
use std::process::ExitCode;

use lh_client::Daemon;
use lh_proto::mcp::{
    McpServerConfig, McpServerInfo, McpServerList, McpServerRemoved, McpToolList, NewMcpServer,
};

use crate::chat::report;

/// Arguments of `lh mcp add`.
#[derive(clap::Args, Debug)]
pub struct AddArgs {
    /// Server name (lowercase letters, digits, - and _): tools appear as mcp__<name>__<tool>.
    pub name: String,
    /// Streamable HTTP endpoint (https://…, or http:// on 127.0.0.1/localhost).
    #[arg(long)]
    pub url: Option<String>,
    /// Environment variable of a stdio server, repeatable: --env TOKEN='${secret:gh}'.
    #[arg(long = "env", value_name = "NAME=VALUE")]
    pub env: Vec<String>,
    /// HTTP header, repeatable: --header 'X-Key=${secret:key}'.
    #[arg(long = "header", value_name = "NAME=VALUE")]
    pub headers: Vec<String>,
    /// Send `Authorization: Bearer <secret>` from this secret account (lh secret set <account>).
    #[arg(long, value_name = "ACCOUNT")]
    pub bearer_secret: Option<String>,
    /// Treat these tools (or `*` patterns) as read: no approval. Repeatable.
    #[arg(long = "read", value_name = "TOOL")]
    pub read: Vec<String>,
    /// Treat these tools as write: approval once per thread is possible. Repeatable.
    #[arg(long = "write", value_name = "TOOL")]
    pub write: Vec<String>,
    /// Hide these tools from the model. Repeatable.
    #[arg(long = "off", value_name = "TOOL")]
    pub off: Vec<String>,
    /// Working folder of a stdio server.
    #[arg(long)]
    pub cwd: Option<String>,
    /// Seconds one call may take (default 60).
    #[arg(long)]
    pub timeout: Option<u64>,
    /// Add to this project's .lh/mcp.yaml instead of the user's mcp.yaml.
    #[arg(long)]
    pub project: Option<String>,
    /// Keep the entry without connecting.
    #[arg(long)]
    pub disabled: bool,
    /// Replace a server with the same name.
    #[arg(long)]
    pub replace: bool,
    #[arg(long)]
    pub json: bool,
    /// stdio: the program and its arguments after `--`: lh mcp add fs -- npx -y server-x /path
    #[arg(last = true, value_name = "COMMAND")]
    pub command: Vec<String>,
}

fn json_out<T: serde::Serialize>(v: &T) {
    println!("{}", serde_json::to_string_pretty(v).expect("json"));
}

fn pairs(v: &[String], what: &str) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    for p in v {
        let (k, val) = p
            .split_once('=')
            .ok_or_else(|| format!("{what} {p}: expected NAME=VALUE"))?;
        out.insert(k.trim().to_string(), val.to_string());
    }
    Ok(out)
}

fn scope_q(project: &Option<String>) -> String {
    match project {
        Some(p) => format!("?workspace={}", lh_client::encode(p)),
        None => String::new(),
    }
}

fn state_ru(s: &McpServerInfo) -> String {
    match s.state.as_str() {
        "connected" => format!("подключён, инструментов: {}", s.tools),
        "disabled" => "выключен".into(),
        "not_connected" => "ещё не подключался".into(),
        _ => format!("ошибка: {}", s.error.as_deref().unwrap_or("")),
    }
}

fn print_server(s: &McpServerInfo) {
    let scope = if s.scope == "project" {
        "  [проект]"
    } else {
        ""
    };
    println!("{}  ({}){scope}  {}", s.name, s.transport, s.target);
    println!("    {}", state_ru(s));
    if let Some(p) = &s.protocol {
        println!(
            "    MCP {p}{}",
            s.server
                .as_deref()
                .map(|v| format!(", сервер {v}"))
                .unwrap_or_default()
        );
    }
    for a in &s.missing_secrets {
        println!("    нет секрета `{a}`: lh secret set {a}");
    }
}

pub async fn add(base: &str, a: AddArgs) -> ExitCode {
    let fail = |m: String| {
        eprintln!("error: {m}");
        ExitCode::from(2)
    };
    let mut c = match (&a.url, a.command.is_empty()) {
        (Some(_), false) => return fail("give either --url or a command after --".into()),
        (None, true) => {
            return fail("give --url <endpoint> or the server command after --".into());
        }
        (Some(u), true) => {
            let mut c = McpServerConfig::new("http");
            c.url = Some(u.clone());
            c
        }
        (None, false) => {
            let mut c = McpServerConfig::new("stdio");
            c.command = Some(a.command[0].clone());
            c.args = a.command[1..].to_vec();
            c
        }
    };
    c.env = match pairs(&a.env, "--env") {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    c.headers = match pairs(&a.headers, "--header") {
        Ok(v) => v,
        Err(e) => return fail(e),
    };
    if let Some(acc) = &a.bearer_secret {
        c.headers
            .insert("Authorization".into(), format!("Bearer ${{secret:{acc}}}"));
    }
    for (list, risk) in [(&a.read, "read"), (&a.write, "write"), (&a.off, "off")] {
        for t in list {
            c.tools.insert(t.clone(), risk.into());
        }
    }
    c.cwd = a.cwd.clone();
    c.timeout_s = a.timeout;
    c.enabled = !a.disabled;
    let req = NewMcpServer {
        name: a.name.clone(),
        workspace: a.project.clone(),
        config: c,
        replace: a.replace,
    };
    let d = Daemon::from_env(base);
    let s: McpServerInfo = match d.post("/v1/mcp/servers", &req).await {
        Ok(s) => s,
        Err(e) => return report(e, base),
    };
    if a.json {
        json_out(&s);
        return ExitCode::SUCCESS;
    }
    println!("MCP-сервер {} добавлен.", s.name);
    print_server(&s);
    ExitCode::SUCCESS
}

pub async fn list(base: &str, project: Option<String>, json: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    let l: McpServerList = match d
        .get(&format!("/v1/mcp/servers{}", scope_q(&project)))
        .await
    {
        Ok(l) => l,
        Err(e) => return report(e, base),
    };
    if json {
        json_out(&l);
        return ExitCode::SUCCESS;
    }
    if l.servers.is_empty() {
        println!(
            "MCP-серверов нет. Добавить: lh mcp add <имя> -- <команда> или lh mcp add <имя> --url <адрес>"
        );
    }
    for s in &l.servers {
        print_server(s);
    }
    ExitCode::SUCCESS
}

pub async fn rm(base: &str, name: String, project: Option<String>) -> ExitCode {
    let d = Daemon::from_env(base);
    match d
        .delete::<McpServerRemoved>(&format!(
            "/v1/mcp/servers/{}{}",
            lh_client::encode(&name),
            scope_q(&project)
        ))
        .await
    {
        Ok(r) => {
            println!("MCP-сервер {} удалён из {}.", r.name, r.file);
            ExitCode::SUCCESS
        }
        Err(e) => report(e, base),
    }
}

pub async fn tools(base: &str, name: String, project: Option<String>, json: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    let l: McpToolList = match d
        .get(&format!(
            "/v1/mcp/servers/{}/tools{}",
            lh_client::encode(&name),
            scope_q(&project)
        ))
        .await
    {
        Ok(l) => l,
        Err(e) => return report(e, base),
    };
    if json {
        json_out(&l);
        return ExitCode::SUCCESS;
    }
    print_server(&l.server);
    for t in &l.tools {
        let risk = if t.hidden {
            "скрыт".to_string()
        } else {
            let r = match t.risk {
                lh_proto::Risk::Read => "чтение",
                lh_proto::Risk::Write => "запись",
                lh_proto::Risk::External => "внешнее",
            };
            let from = match t.risk_from.as_str() {
                "rule" => "правило",
                "read_only_hint" => "readOnlyHint",
                _ => "по умолчанию",
            };
            format!("{r} ({from})")
        };
        let mut d: String = t
            .description
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if d.chars().count() > 90 {
            d = d.chars().take(89).collect::<String>() + "…";
        }
        println!("  {}  [{risk}]\n      {d}", t.name);
    }
    ExitCode::SUCCESS
}
