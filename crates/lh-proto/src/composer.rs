//! Chat composer wire types (spec: composer-context): thread project and model, `/` commands,
//! tool hints and `@` context references.

use serde::{Deserialize, Deserializer, Serialize};

/// A context reference sent with a message: `{kind, id}`. The daemon resolves it; the client
/// never sends the content.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ContextRef {
    /// One of [`CONTEXT_KINDS`].
    pub kind: String,
    pub id: String,
}

impl ContextRef {
    pub fn new(kind: impl Into<String>, id: impl Into<String>) -> ContextRef {
        ContextRef {
            kind: kind.into(),
            id: id.into(),
        }
    }

    /// Parse `kind:id` (the id may contain `:`).
    pub fn parse(s: &str) -> Result<ContextRef, String> {
        let (k, id) = s
            .split_once(':')
            .ok_or_else(|| format!("`{s}`: expected kind:id, e.g. task:0193…"))?;
        let (k, id) = (k.trim(), id.trim());
        if !CONTEXT_KINDS.contains(&k) {
            return Err(format!(
                "`{k}`: unknown context kind (expected one of: {})",
                CONTEXT_KINDS.join(", ")
            ));
        }
        if id.is_empty() {
            return Err(format!("`{s}`: the id is empty"));
        }
        Ok(ContextRef::new(k, id))
    }
}

impl std::fmt::Display for ContextRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.kind, self.id)
    }
}

/// Kinds a [`ContextRef`] may have.
pub const CONTEXT_KINDS: &[&str] = &[
    "task",
    "project",
    "workspace",
    "fact",
    "event",
    "thread",
    "file",
    "person",
];

/// Most context references in one message.
pub const MAX_CONTEXT_REFS: usize = 10;

/// `PATCH /v1/threads/{id}` body. A field that is absent is unchanged; `null` clears it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ThreadPatch {
    /// Task project (outcome) id the thread is about.
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub project_id: Option<Option<String>>,
    /// Model address used when a message names none.
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub model: Option<Option<String>>,
    /// Workspace project id the thread is about (spec: workspace-links).
    #[serde(
        default,
        deserialize_with = "double_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub workspace_id: Option<Option<String>>,
    /// New title (spec: thread-organization, "Rename").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Pin or unpin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pinned: Option<bool>,
    /// Archive (`true`) or bring back from the archive (`false`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived: Option<bool>,
}

/// `Some(None)` for an explicit `null`, `None` when the field is absent.
fn double_option<'de, D, T>(d: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d).map(Some)
}

/// A built-in composer command (runs in the client without the model).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandInfo {
    /// Name without the slash, e.g. `capture`.
    pub name: String,
    /// Argument placeholder, e.g. `<текст>`; empty when it takes none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub args: String,
    pub description: String,
    /// Module the command needs on, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
}

/// A tool the agent may call in this thread now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolInfo {
    pub name: String,
    pub description: String,
    /// `read`, `write` or `external`.
    pub risk: crate::Risk,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
}

/// `GET /v1/composer/commands`: built-in commands and tools for the modules that are on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposerCommands {
    pub commands: Vec<CommandInfo>,
    pub tools: Vec<ToolInfo>,
}

/// The built-in commands: `(name, args, description, module)`.
pub const COMMANDS: &[(&str, &str, &str, Option<&str>)] = &[
    ("capture", "<текст>", "Записать во Входящие", None),
    ("brief", "", "Сводка на сегодня", Some("productivity")),
    (
        "now",
        "[@контекст]",
        "Что делать сейчас",
        Some("productivity"),
    ),
    (
        "remember",
        "<факт>",
        "Предложить факт для памяти (на проверку)",
        None,
    ),
    (
        "model",
        "<provider/model>",
        "Сменить модель этого разговора",
        None,
    ),
    (
        "project",
        "<название | ->",
        "Привязать разговор к проекту (- отвязать)",
        Some("productivity"),
    ),
    ("say", "[текст]", "Озвучить текст или последний ответ", None),
];

/// [`COMMANDS`] as wire values.
pub fn commands() -> Vec<CommandInfo> {
    COMMANDS
        .iter()
        .map(|(n, a, d, m)| CommandInfo {
            name: (*n).into(),
            args: (*a).into(),
            description: (*d).into(),
            module: m.map(str::to_string),
        })
        .collect()
}

/// A typed `/command args` line, when its name is a built-in command; anything else (an
/// unknown command, a path like `/tmp`) is ordinary text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlashCommand {
    pub name: String,
    pub args: String,
}

impl SlashCommand {
    pub fn parse(text: &str) -> Option<SlashCommand> {
        let t = text.trim_start();
        let rest = t.strip_prefix('/')?;
        let (name, args) = match rest.find(char::is_whitespace) {
            Some(i) => (&rest[..i], rest[i..].trim()),
            None => (rest, ""),
        };
        COMMANDS
            .iter()
            .any(|(n, ..)| *n == name)
            .then(|| SlashCommand {
                name: name.into(),
                args: args.into(),
            })
    }
}

/// One item of the `@` picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextItem {
    /// A [`CONTEXT_KINDS`] kind, or `gtd_context` (a filter for `/now`, not a reference).
    pub kind: String,
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    /// Cannot be attached for the given model (private fact, cloud model).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub disabled: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// A group of the `@` picker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextGroup {
    /// `tasks`, `projects`, `facts`, `events`, `threads`, `files`, `contexts`.
    pub id: String,
    pub title: String,
    pub items: Vec<ContextItem>,
}

/// `GET /v1/composer/context?q=&model=`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextSearch {
    pub groups: Vec<ContextGroup>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slash_parse() {
        let c = SlashCommand::parse("/capture купить молоко").unwrap();
        assert_eq!(
            (c.name.as_str(), c.args.as_str()),
            ("capture", "купить молоко")
        );
        assert_eq!(SlashCommand::parse("/brief").unwrap().args, "");
        assert!(SlashCommand::parse("/tmp/x is a path").is_none());
        assert!(SlashCommand::parse("hello /capture").is_none());
    }

    #[test]
    fn ref_parse() {
        let r = ContextRef::parse("event:cal:uid:1").unwrap();
        assert_eq!((r.kind.as_str(), r.id.as_str()), ("event", "cal:uid:1"));
        assert!(ContextRef::parse("bogus:1").is_err());
        assert!(ContextRef::parse("task:").is_err());
    }

    #[test]
    fn patch_null_vs_absent() {
        let p: ThreadPatch = serde_json::from_str(r#"{"project_id": null}"#).unwrap();
        assert_eq!(p.project_id, Some(None));
        assert_eq!(p.model, None);
        let p: ThreadPatch = serde_json::from_str(r#"{"project_id": "x"}"#).unwrap();
        assert_eq!(p.project_id, Some(Some("x".into())));
    }
}
