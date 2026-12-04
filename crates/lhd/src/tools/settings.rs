//! Settings tools (spec: settings, "Settings change by a phrase"; design §10): `settings_get`
//! (read) and `settings_change` (write, asks on every call). The approval card shows each key
//! with its old and new value and, for a module toggle, what turns on or off. Keys that widen
//! the agent's own permissions are refused before anyone is asked.

use lh_core::i18n::{Lang, t};
use std::sync::Arc;

use futures::future::BoxFuture;
use lh_proto::Risk;
use serde_json::{Map, Value, json};

use super::{Tool, ToolCtx};
use crate::modules::ModuleRegistry;
use crate::settings::{Settings, SettingsFile, get_path};

/// Keys the assistant may not change (only the user, in the app or CLI).
pub const PROTECTED: &[&str] = &["tools", "mcp", "backup", "memory.engine"];

/// Checks that need the daemon (the model provider of `default_model`).
pub type Extra = Arc<dyn Fn(&SettingsFile) -> Result<(), String> + Send + Sync>;

/// `(name, module, part)` of a module-scoped tool.
pub type ScopedTool = (String, String, Option<String>);

/// Shared by both tools.
pub struct SettingsTools {
    pub settings: Settings,
    pub modules: Arc<ModuleRegistry>,
    /// `(name, module, part)` of module tools, for describing module toggles. Filled once the
    /// whole tool registry is built (module tools are registered after the settings tools).
    pub scoped: Arc<std::sync::OnceLock<Vec<ScopedTool>>>,
    pub extra: Extra,
}

fn protected(key: &str) -> bool {
    PROTECTED
        .iter()
        .any(|p| key == *p || key.starts_with(&format!("{p}.")))
}

/// The protected key a merge patch would touch, if any. A key is not enough: a parent such as
/// `memory` with the value `{"engine": …}` (or `null`, which resets the whole section) changes
/// `memory.engine` too, so every path of the patch is checked, and a leaf (scalar or `null`)
/// above a protected key counts as touching it.
fn protected_in(patch: &Value) -> Option<String> {
    fn walk(v: &Value, path: &str) -> Option<String> {
        if !path.is_empty() && protected(path) {
            return Some(path.to_string());
        }
        match v {
            Value::Object(m) => m.iter().find_map(|(k, v)| {
                let p = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                walk(v, &p)
            }),
            _ => PROTECTED
                .iter()
                .find(|p| p.starts_with(&format!("{path}.")))
                .map(|p| p.to_string()),
        }
    }
    walk(patch, "")
}

/// A merge patch from dotted keys: `[("a.b", 1)]` → `{"a": {"b": 1}}`.
pub fn patch_from_pairs(pairs: &[(String, Value)]) -> Result<Value, String> {
    let mut root = Map::new();
    for (key, value) in pairs {
        let parts: Vec<&str> = key.split('.').collect();
        if parts.iter().any(|p| p.trim().is_empty()) {
            return Err(format!("invalid settings key `{key}`"));
        }
        let mut node = &mut root;
        for (i, p) in parts.iter().enumerate() {
            if i + 1 == parts.len() {
                if node.contains_key(*p) {
                    return Err(format!("key `{key}` is given twice"));
                }
                node.insert(p.to_string(), value.clone());
            } else {
                let child = node
                    .entry(p.to_string())
                    .or_insert_with(|| Value::Object(Map::new()));
                node = child
                    .as_object_mut()
                    .ok_or_else(|| format!("key `{key}` conflicts with another key"))?;
            }
        }
    }
    Ok(Value::Object(root))
}

fn pairs(args: &Value) -> Result<Vec<(String, Value)>, String> {
    let list = args
        .get("changes")
        .and_then(Value::as_array)
        .ok_or("`changes` must be a list of {key, value}")?;
    if list.is_empty() {
        return Err("`changes` is empty".into());
    }
    list.iter()
        .map(|c| {
            let key = c
                .get("key")
                .and_then(Value::as_str)
                .ok_or("each change needs a `key`")?
                .trim()
                .to_string();
            Ok((key, c.get("value").cloned().unwrap_or(Value::Null)))
        })
        .collect()
}

fn show(v: &Value, lang: Lang) -> String {
    match v {
        Value::Null => t(lang, "value.not_set").into(),
        Value::String(s) => s.clone(),
        v => v.to_string(),
    }
}

impl SettingsTools {
    fn patch(&self, args: &Value) -> Result<Value, String> {
        let patch = patch_from_pairs(&pairs(args)?)?;
        if let Some(k) = protected_in(&patch) {
            return Err(format!(
                "`{k}` can only be changed by the user (Settings in the app, or `lh settings set`), not by the assistant"
            ));
        }
        Ok(patch)
    }

    fn describe(&self, args: &Value, lang: Lang) -> Result<String, String> {
        let patch = self.patch(args)?;
        let extra = self.extra.clone();
        let p = self
            .settings
            .preview(&patch, &move |s| extra(s))
            .map_err(|e| e.to_string())?;
        if p.changes.is_empty() {
            return Err("nothing to change: the settings already have these values".into());
        }
        let mut out = String::from(t(lang, "approval.settings"));
        for c in &p.changes {
            out.push_str(&format!(
                "\n- {}: {} → {}",
                c.key,
                show(&c.old, lang),
                show(&c.new, lang)
            ));
        }
        for c in &p.changes {
            if let Some((m, part)) = self.modules.toggle_of(&c.key) {
                let verb = if c.new == Value::Bool(true) {
                    t(lang, "approval.turns_on")
                } else {
                    t(lang, "approval.turns_off")
                };
                out.push_str(&format!(
                    "\n\n{verb}: {}",
                    self.modules.describe(
                        m,
                        part,
                        self.scoped.get().map(Vec::as_slice).unwrap_or_default(),
                        lang,
                    )
                ));
            }
        }
        Ok(out)
    }
}

/// `settings_get {key?}`.
pub struct SettingsGet(pub Arc<SettingsTools>);

impl Tool for SettingsGet {
    fn name(&self) -> &str {
        "settings_get"
    }

    fn description(&self) -> &str {
        "Read the user's Little Helper settings (effective values with defaults). Without `key` returns the whole document; with a dotted key such as `modules.productivity.enabled` or `nudges.tone` returns that value. Use it before proposing a settings change."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "key": {"type": "string", "description": "Dotted key, e.g. nudges.tone. Default: everything."}
            },
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let doc = self.0.settings.effective();
            match args.get("key").and_then(Value::as_str).map(str::trim) {
                None | Some("") => Ok(doc.to_string()),
                Some(k) => get_path(&doc, k)
                    .map(|v| json!({"key": k, "value": v}).to_string())
                    .ok_or_else(|| format!("unknown settings key `{k}`")),
            }
        })
    }
}

/// `settings_change {changes: [{key, value}]}`.
pub struct SettingsChange(pub Arc<SettingsTools>);

impl Tool for SettingsChange {
    fn name(&self) -> &str {
        "settings_change"
    }

    fn description(&self) -> &str {
        "Change the user's Little Helper settings when the user asks (\"включи модуль продуктивности\", \"напоминай реже\"). The user sees each key with its old and new value and confirms before anything changes. Keys are dotted, e.g. modules.productivity.enabled (true/false), modules.productivity.goals, modules.productivity.weekly_review, nudges.tone (neutral|supportive|business|coach), nudges.stalled_frequency (review_only|weekly|every_3_days|daily), nudges.daily_limit, nudges.weekly_capacity_h (hours a week for planned work, 1-120), default_model. A null value restores the default. Tool, MCP and backup settings cannot be changed here."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "changes": {
                    "type": "array",
                    "minItems": 1,
                    "items": {
                        "type": "object",
                        "properties": {
                            "key": {"type": "string", "description": "Dotted settings key."},
                            "value": {"description": "New value (null = default)."}
                        },
                        "required": ["key", "value"],
                        "additionalProperties": false
                    }
                }
            },
            "required": ["changes"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Write
    }

    fn always_ask(&self) -> bool {
        true
    }

    fn prepare(&self, args: &Value) -> Result<Option<String>, String> {
        self.prepare_in(args, &ToolCtx::default())
    }

    fn prepare_in(&self, args: &Value, ctx: &ToolCtx) -> Result<Option<String>, String> {
        self.0.describe(args, ctx.lang).map(Some)
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let patch = self.0.patch(&args)?;
            let extra = self.0.extra.clone();
            let applied = self
                .0
                .settings
                .patch(&patch, &move |s| extra(s))
                .map_err(|e| e.to_string())?;
            Ok(json!({
                "changed": applied.keys,
                "restart_required": applied.restart_required,
            })
            .to_string())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_to_patch() {
        let p = patch_from_pairs(&[
            ("modules.productivity.enabled".into(), json!(true)),
            ("nudges.tone".into(), json!("coach")),
            ("modules.productivity.goals".into(), Value::Null),
        ])
        .unwrap();
        assert_eq!(
            p,
            json!({"modules": {"productivity": {"enabled": true, "goals": null}}, "nudges": {"tone": "coach"}})
        );
        assert!(patch_from_pairs(&[("a".into(), json!(1)), ("a".into(), json!(2))]).is_err());
        assert!(patch_from_pairs(&[("a".into(), json!(1)), ("a.b".into(), json!(2))]).is_err());
        assert!(patch_from_pairs(&[("a..b".into(), json!(1))]).is_err());
    }

    #[test]
    fn protected_keys() {
        assert!(protected("tools.shell.network"));
        assert!(protected("tools"));
        assert!(protected("memory.engine"));
        assert!(!protected("memory.extract"));
        assert!(!protected("toolsx"));
    }

    /// A parent key with an object or `null` value must not reach a protected key.
    #[test]
    fn protected_key_behind_a_parent_refused() {
        let refused = |key: &str, value: Value| {
            let patch = patch_from_pairs(&[(key.into(), value)]).unwrap();
            protected_in(&patch)
        };
        assert_eq!(
            refused("memory", json!({"engine": "sqlite"})).as_deref(),
            Some("memory.engine")
        );
        assert_eq!(
            refused("memory", Value::Null).as_deref(),
            Some("memory.engine")
        );
        assert_eq!(
            refused("memory", json!("x")).as_deref(),
            Some("memory.engine")
        );
        assert_eq!(
            refused("tools.shell", json!({"network": true})).as_deref(),
            Some("tools")
        );
        assert_eq!(refused("backup", Value::Null).as_deref(), Some("backup"));
        assert_eq!(refused("memory", json!({"extract": false})), None);
        assert_eq!(refused("memory.extract", json!(false)), None);
        assert_eq!(refused("nudges", Value::Null), None);
        assert_eq!(refused("modules.productivity.enabled", json!(true)), None);
    }
}
