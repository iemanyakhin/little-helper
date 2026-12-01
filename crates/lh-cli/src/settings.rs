//! `lh settings get|set|reset` and `lh module list|enable|disable` through the daemon
//! (spec: cli-settings).

use std::process::ExitCode;

use lh_client::{Daemon, Error as Failure};
use lh_proto::ModuleInfo;
use serde_json::{Map, Value};

use crate::chat::report;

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
        println!(
            "Restart the daemon to apply: {} (lh service restart)",
            v.restart_required.join(", ")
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

fn on(b: bool) -> &'static str {
    if b { "on" } else { "off" }
}

fn print_module(m: &ModuleInfo) {
    println!("{}  {}  ({})", m.id, on(m.enabled), m.title);
    if !m.parts.is_empty() {
        let parts: Vec<String> = m
            .parts
            .iter()
            .map(|p| format!("{} {}", p.id, on(p.enabled)))
            .collect();
        println!("  parts:   {}", parts.join(", "));
    }
    let items = |v: &[lh_proto::ModuleItem]| -> String {
        if v.is_empty() {
            return "none".into();
        }
        v.iter()
            .map(|i| {
                if i.active {
                    i.id.clone()
                } else {
                    format!("{} (inactive)", i.id)
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    println!("  screens: {}", items(&m.screens));
    println!("  jobs:    {}", items(&m.jobs));
    println!("  tools:   {}", items(&m.tools));
}

pub async fn module_list(base: &str, json: bool) -> ExitCode {
    let d = Daemon::from_env(base);
    let r = async {
        let list = d.modules().await?;
        if json {
            println!("{}", serde_json::to_string_pretty(&list).expect("json"));
        } else {
            for m in &list.modules {
                print_module(m);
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
        match (part, enable) {
            (None, true) => println!("Turned on: {} — {}", m.title, m.description),
            (None, false) => println!("Turned off: {} (its data is kept)", m.title),
            (Some(p), true) => println!("Turned on part `{p}` of {}", m.title),
            (Some(p), false) => println!("Turned off part `{p}` of {} (its data is kept)", m.title),
        }
        if enable {
            print_module(m);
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
