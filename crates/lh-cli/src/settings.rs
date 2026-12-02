//! `lh settings get|set|reset` and `lh module list|enable|disable` through the daemon
//! (spec: cli-settings).

use std::process::ExitCode;

use lh_client::{Daemon, Error as Failure};
use lh_proto::ModuleInfo;
use serde_json::{Map, Value};

use crate::chat::report;
use crate::lang::{Lang, t};
use lh_core::tr;

fn get_path<'a>(doc: &'a Value, key: &str) -> Option<&'a Value> {
    key.split('.').try_fold(doc, |v, k| v.as_object()?.get(k))
}

/// `{"a": {"b": value}}` for key `a.b`.
fn nested(key: &str, value: Value) -> Value {
    key.rsplit('.').fold(value, |v, k| {
        let mut m = Map::new();
        m.insert(k.to_string(), v);
        Value::Object(m)
    })
}

/// A value for `key` from the command line: YAML, except that string settings take the text
/// verbatim (`21:00`, `chatgpt/gpt-6-luna` are never reinterpreted).
pub fn parse_value(current: Option<&Value>, text: &str) -> Value {
    if matches!(current, Some(Value::String(_))) {
        return Value::String(text.to_string());
    }
    serde_norway::from_str::<Value>(text).unwrap_or_else(|_| Value::String(text.to_string()))
}

fn print_value(v: &Value) {
    match v {
        Value::String(s) => println!("{s}"),
        Value::Object(_) | Value::Array(_) => {
            print!(
                "{}",
                serde_norway::to_string(v).unwrap_or_else(|_| v.to_string())
            )
        }
        v => println!("{v}"),
    }
}

fn done(d: &Daemon, r: Result<ExitCode, Failure>) -> ExitCode {
    match r {
        Ok(c) => c,
        Err(f) => report(f, d.base()),
    }
}

pub async fn get(base: &str, key: Option<&str>, json: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let v = d.settings().await?.values;
        let v = match key {
            None => &v,
            Some(k) => match get_path(&v, k) {
                Some(x) => x,
                None => {
                    eprintln!("error: unknown settings key `{k}`");
                    return Ok(ExitCode::from(1));
                }
            },
        };
        if json {
            println!("{}", serde_json::to_string_pretty(v).expect("json"));
        } else {
            print_value(v);
        }
        Ok(ExitCode::SUCCESS)
    }
    .await;
    done(&d, r)
}

async fn apply(d: &Daemon, key: &str, value: Value) -> Result<ExitCode, Failure> {
    let v = d.patch_settings(&nested(key, value)).await?;
    if let Some(now) = get_path(&v.values, key) {
        print!("{key} = ");
        print_value(now);
    }
    if !v.restart_required.is_empty() {
        // the language after this change (`lh settings set ui.language en` answers in English)
        let l = get_path(&v.values, "ui.language")
            .and_then(Value::as_str)
            .and_then(Lang::parse)
            .unwrap_or_else(crate::lang::cached);
        println!(
            "{}",
            tr!(
                l,
                "cli.settings.restart",
                keys = v.restart_required.join(", ")
            )
        );
    }
    Ok(ExitCode::SUCCESS)
}

pub async fn set(base: &str, key: &str, text: &str) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let current = d.settings().await?.values;
        apply(&d, key, parse_value(get_path(&current, key), text)).await
    }
    .await;
    done(&d, r)
}

pub async fn reset(base: &str, key: &str) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = apply(&d, key, Value::Null).await;
    done(&d, r)
}

fn on(b: bool, l: Lang) -> &'static str {
    if b {
        t(l, "cli.module.on")
    } else {
        t(l, "cli.module.off")
    }
}

fn print_module(m: &ModuleInfo, l: Lang) {
    println!("{}  {}  ({})", m.id, on(m.enabled, l), m.title);
    if !m.parts.is_empty() {
        let parts: Vec<String> = m
            .parts
            .iter()
            .map(|p| format!("{} {}", p.id, on(p.enabled, l)))
            .collect();
        println!("  {} {}", t(l, "cli.module.parts"), parts.join(", "));
    }
    let items = |v: &[lh_proto::ModuleItem]| -> String {
        if v.is_empty() {
            return t(l, "value.none").into();
        }
        v.iter()
            .map(|i| {
                if i.active {
                    i.id.clone()
                } else {
                    tr!(l, "cli.module.inactive", id = i.id)
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    println!("  {} {}", t(l, "cli.module.screens"), items(&m.screens));
    println!("  {} {}", t(l, "cli.module.jobs"), items(&m.jobs));
    println!("  {} {}", t(l, "cli.module.tools"), items(&m.tools));
}

pub async fn module_list(base: &str, json: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let list = d.modules().await?;
        if json {
            println!("{}", serde_json::to_string_pretty(&list).expect("json"));
        } else {
            let l = crate::lang::get(&d).await;
            for m in &list.modules {
                print_module(m, l);
            }
        }
        Ok(ExitCode::SUCCESS)
    }
    .await;
    done(&d, r)
}

pub async fn module_switch(base: &str, id: &str, part: Option<&str>, enable: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let list = d.modules().await?;
        let Some(m) = list.modules.iter().find(|m| m.id == id) else {
            let known: Vec<&str> = list.modules.iter().map(|m| m.id.as_str()).collect();
            eprintln!(
                "error: unknown module `{id}`; modules: {}",
                known.join(", ")
            );
            return Ok(ExitCode::from(1));
        };
        if let Some(p) = part
            && !m.parts.iter().any(|x| x.id == p)
        {
            let known: Vec<&str> = m.parts.iter().map(|x| x.id.as_str()).collect();
            eprintln!(
                "error: module `{id}` has no part `{p}`; parts: {}",
                known.join(", ")
            );
            return Ok(ExitCode::from(1));
        }
        let key = match part {
            Some(p) => format!("modules.{id}.{p}"),
            None => format!("modules.{id}.enabled"),
        };
        d.patch_settings(&nested(&key, Value::Bool(enable))).await?;
        let list = d.modules().await?;
        let m = list.modules.iter().find(|m| m.id == id).expect("module");
        let l = crate::lang::get(&d).await;
        let msg = match (part, enable) {
            (None, true) => tr!(
                l,
                "cli.module.turned_on",
                title = m.title,
                description = m.description
            ),
            (None, false) => tr!(l, "cli.module.turned_off", title = m.title),
            (Some(p), true) => tr!(l, "cli.module.part_on", part = p, title = m.title),
            (Some(p), false) => tr!(l, "cli.module.part_off", part = p, title = m.title),
        };
        println!("{msg}");
        if enable {
            print_module(m, l);
        }
        Ok(ExitCode::SUCCESS)
    }
    .await;
    done(&d, r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn values_from_text() {
        let s = json!("x");
        assert_eq!(parse_value(Some(&s), "21:00"), json!("21:00"));
        assert_eq!(parse_value(Some(&json!(3)), "5"), json!(5));
        assert_eq!(parse_value(Some(&json!(false)), "true"), json!(true));
        assert_eq!(parse_value(None, "[app, brief]"), json!(["app", "brief"]));
        assert_eq!(parse_value(Some(&json!(3)), "lots"), json!("lots"));
        assert_eq!(nested("a.b", json!(1)), json!({"a": {"b": 1}}));
    }
}
