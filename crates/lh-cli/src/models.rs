//! `lh models`, `lh ask`, `lh secret` (specs: cli-models, chatgpt-signin).

use std::io::Write;
use std::process::ExitCode;
use std::sync::Arc;

use futures::StreamExt;
use lh_models::auth::chatgpt::oauth::MANAGE_USAGE_URL;
use lh_models::{ChatRequest, Client, Event, KeySource, KeyStatus, ModelError, Registry, Usage};
use lh_platform::secrets::{self, SecretStore};
use serde_json::{Value, json};

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("error: {msg}");
    ExitCode::from(1)
}

fn model_fail(e: &ModelError) -> ExitCode {
    eprintln!(
        "{}",
        crate::lang::error_lines(crate::lang::cached(), e.kind.as_str(), &e.message)
    );
    ExitCode::from(1)
}

fn store() -> Result<Arc<dyn SecretStore>, secrets::SecretError> {
    secrets::default_store().map(Arc::from)
}

pub(crate) fn client() -> Result<Client, String> {
    let paths = lh_platform::paths::current();
    let registry = Registry::load(&paths.config).map_err(|e| e.to_string())?;
    let store = store().map_err(|e| e.to_string())?;
    let chatgpt = crate::chatgpt::auth(store.clone());
    Ok(Client::new(registry, store).with_token_source(lh_models::auth::chatgpt::NAME, chatgpt))
}

fn key_text(c: &Client, status: &KeyStatus, source: &KeySource) -> String {
    if let KeySource::OAuth(n) = source {
        match status {
            KeyStatus::Ok => {
                let label = c.token_source(n).and_then(|s| s.label());
                return format!("signed in ({})", label.as_deref().unwrap_or(n));
            }
            KeyStatus::Missing => return format!("not signed in ({source}; {})", source.hint()),
            _ => {}
        }
    }
    match status {
        KeyStatus::Ok => "ok".into(),
        KeyStatus::Missing => format!("missing ({source})"),
        KeyStatus::NotNeeded => "not needed".into(),
        KeyStatus::Error(e) => format!("error ({source}: {e})"),
    }
}

/// Key text of a provider as the daemon reports it (spec: daemon-secrets, "lh reads through the
/// daemon").
fn daemon_key_text(p: &lh_proto::ProviderInfo, source: Option<&KeySource>) -> String {
    use lh_proto::KeyState;
    let src = source.map_or_else(|| "?".to_string(), |s| s.to_string());
    let hint = source.map(KeySource::hint).unwrap_or_default();
    match (p.key, &p.key_error) {
        (KeyState::Ok, _) => "ok".into(),
        (KeyState::NotNeeded, _) => "not needed".into(),
        (KeyState::SignedIn, _) => format!("signed in ({src})"),
        (_, Some(e)) => format!("error ({src}: {e})"),
        (KeyState::SignedOut, None) => format!("not signed in ({src}; {hint})"),
        (KeyState::Missing, None) => format!("missing ({src})"),
    }
}

/// `lh models` from the running daemon: it holds the keys, so `lh` reads no secret itself.
/// `None` when no daemon answers (no API token, or nothing listens).
async fn models_from_daemon(
    base: &str,
    provider: Option<&str>,
    json_out: bool,
) -> Option<ExitCode> {
    let d = lh_client::Daemon::from_env(base);
    if !d.has_token() {
        return None;
    }
    let list = match d.models().await {
        Ok(l) => l,
        Err(lh_client::Error::NotRunning) => return None,
        Err(e) => return Some(fail(e)),
    };
    let paths = lh_platform::paths::current();
    let registry = Registry::load(&paths.config).ok();
    let local = |id: &str| {
        registry
            .as_ref()
            .and_then(|r| r.iter().find(|p| p.id == id))
    };
    let rows: Vec<_> = list
        .providers
        .iter()
        .filter(|p| provider.is_none_or(|id| p.id == id))
        .collect();
    if let Some(id) = provider
        && rows.is_empty()
    {
        return Some(fail(format!("unknown provider `{id}`")));
    }
    if json_out {
        let v: Vec<Value> = rows
            .iter()
            .map(|p| {
                let cfg = local(&p.id);
                json!({
                    "id": p.id,
                    "protocol": p.protocol,
                    "base_url": cfg.map(|c| c.base_url.clone()),
                    "models": p.models,
                    "key_source": cfg.map(|c| c.key.to_string()),
                    "key": match (p.key, &p.key_error) {
                        (_, Some(_)) => "error",
                        (lh_proto::KeyState::Ok | lh_proto::KeyState::SignedIn, _) => "ok",
                        (lh_proto::KeyState::NotNeeded, _) => "not needed",
                        _ => "missing",
                    },
                    "catalog": p.catalog.as_ref().map(|c| json!(c))
                        .or_else(|| p.catalog_error.as_ref().map(|e| json!({"error": e})))
                        .unwrap_or(Value::Null),
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&v).expect("json"));
        return Some(ExitCode::SUCCESS);
    }
    for p in rows {
        let cfg = local(&p.id);
        let models = if p.models.is_empty() {
            "-".to_string()
        } else {
            p.models.join(", ")
        };
        println!(
            "{:<11} {:<19} {}  models: {}  key: {}",
            p.id,
            p.protocol,
            cfg.map_or("-", |c| c.base_url.as_str()),
            models,
            daemon_key_text(p, cfg.map(|c| &c.key))
        );
        match (&p.catalog, &p.catalog_error) {
            (Some(cat), _) if cat.is_empty() => println!("    (no models listed for this account)"),
            (Some(cat), _) => {
                let w = cat
                    .iter()
                    .map(|m| m.display_name.chars().count())
                    .max()
                    .unwrap_or(0);
                for m in cat {
                    println!("    {:<w$}  {}/{}", m.display_name, p.id, m.id);
                }
            }
            (None, Some(e)) => println!("    model catalog unavailable: {e}"),
            (None, None) => {}
        }
    }
    Some(ExitCode::SUCCESS)
}

pub async fn models(base: &str, provider: Option<&str>, json_out: bool) -> ExitCode {
    if let Some(code) = models_from_daemon(base, provider, json_out).await {
        return code;
    }
    let c = match client() {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let list: Vec<_> = c
        .registry()
        .iter()
        .filter(|p| provider.is_none_or(|id| p.id == id))
        .collect();
    if let Some(id) = provider
        && list.is_empty()
    {
        return fail(format!("unknown provider `{id}`"));
    }
    if json_out {
        let mut v: Vec<Value> = Vec::new();
        for p in &list {
            let status = c.key_status(p);
            let catalog = if p.siwc && status == KeyStatus::Ok {
                match c.catalog(&p.id).await {
                    Ok(cat) => json!(cat),
                    Err(e) => json!({"error": e.to_string()}),
                }
            } else {
                Value::Null
            };
            v.push(json!({
                    "id": p.id,
                    "protocol": p.protocol.as_str(),
                    "base_url": p.base_url,
                    "models": p.models,
                    "key_source": p.key.to_string(),
                    "key": match status {
                        KeyStatus::Ok => "ok",
                        KeyStatus::Missing => "missing",
                        KeyStatus::NotNeeded => "not needed",
                        KeyStatus::Error(_) => "error",
                    },
                    "catalog": catalog,
            }));
        }
        println!("{}", serde_json::to_string_pretty(&v).expect("json"));
        return ExitCode::SUCCESS;
    }
    for p in list {
        let models = if p.models.is_empty() {
            "-".to_string()
        } else {
            p.models.join(", ")
        };
        println!(
            "{:<11} {:<19} {}  models: {}  key: {}",
            p.id,
            p.protocol.as_str(),
            p.base_url,
            models,
            key_text(&c, &c.key_status(p), &p.key)
        );
        if p.siwc && c.key_status(p) == KeyStatus::Ok {
            // The signed-in account's own catalog: display name and the id to use.
            match c.catalog(&p.id).await {
                Ok(cat) if cat.is_empty() => println!("    (no models listed for this account)"),
                Ok(cat) => {
                    let w = cat
                        .iter()
                        .map(|m| m.display_name.chars().count())
                        .max()
                        .unwrap_or(0);
                    for m in cat {
                        println!("    {:<w$}  {}/{}", m.display_name, p.id, m.id);
                    }
                }
                Err(e) => println!("    model catalog unavailable: {e}"),
            }
        }
    }
    ExitCode::SUCCESS
}

pub async fn remote_models(provider: &str, filter: Option<&str>, json_out: bool) -> ExitCode {
    let c = match client() {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    let ids = match c.remote_models(provider).await {
        Ok(ids) => ids,
        Err(e) => return model_fail(&e),
    };
    let needle = filter.map(str::to_lowercase);
    let ids: Vec<String> = ids
        .into_iter()
        .filter(|id| {
            needle
                .as_deref()
                .is_none_or(|n| id.to_lowercase().contains(n))
        })
        .collect();
    if json_out {
        println!("{}", serde_json::to_string_pretty(&ids).expect("json"));
    } else {
        for id in ids {
            println!("{id}");
        }
    }
    ExitCode::SUCCESS
}

fn print_usage(u: Option<Usage>) {
    if let Some(u) = u {
        let n = |v: Option<u64>| v.map_or("?".to_string(), |v| v.to_string());
        eprintln!(
            "tokens: in {}, out {}",
            n(u.input_tokens),
            n(u.output_tokens)
        );
    }
}

pub async fn ask(
    model: &str,
    system: Option<String>,
    schema_file: Option<&std::path::Path>,
    prompt: &str,
) -> ExitCode {
    let c = match client() {
        Ok(c) => c,
        Err(e) => return fail(e),
    };
    if let Ok((p, _)) = c.registry().resolve(model)
        && p.siwc
    {
        eprintln!("Using ChatGPT plan · Manage usage: {MANAGE_USAGE_URL}");
    }
    let mut req = ChatRequest {
        system,
        ..ChatRequest::user(model, prompt)
    };
    if let Some(f) = schema_file {
        let schema = std::fs::read_to_string(f)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str::<Value>(&t).map_err(|e| e.to_string()));
        match schema {
            Ok(s) => req.response_schema = Some(s),
            Err(e) => return fail(format!("{}: {e}", f.display())),
        }
        return match c.complete(req).await {
            Ok(a) => {
                println!("{}", a.json.unwrap_or(Value::Null));
                print_usage(a.usage);
                ExitCode::SUCCESS
            }
            Err(e) => {
                if let Some(raw) = &e.raw {
                    eprintln!("raw answer: {raw}");
                }
                model_fail(&e)
            }
        };
    }
    let mut out = std::io::stdout();
    let mut stream = c.stream(req);
    let mut usage = None;
    let mut ends_with_newline = true;
    while let Some(ev) = stream.next().await {
        match ev {
            Event::TextDelta(t) => {
                let _ = out.write_all(t.as_bytes());
                let _ = out.flush();
                ends_with_newline = t.ends_with('\n');
            }
            Event::ToolCall(call) => eprintln!("[tool call {} {}]", call.name, call.args),
            Event::Usage(u) => usage = Some(u),
            Event::Done(_) => {
                if !ends_with_newline {
                    println!();
                }
                print_usage(usage);
                return ExitCode::SUCCESS;
            }
            Event::Error(e) => {
                if !ends_with_newline {
                    println!();
                }
                return model_fail(&e);
            }
        }
    }
    fail("stream ended without a result")
}
