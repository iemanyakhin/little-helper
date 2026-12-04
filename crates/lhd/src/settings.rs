//! `settings.yaml` in the config directory (specs: threads "Default model setting", settings,
//! module-registry).
//!
//! The file is read at start and re-read when its modification time or size changes. The check
//! is a `stat` on every read of a setting, instead of a background poll (see design.md). One
//! [`Settings`] handle is shared (cheap clone) so every reader sees the same state and the same
//! change events.
//!
//! Changes go through [`Settings::patch`]: a JSON merge patch (RFC 7396) whose keys must exist
//! in the schema (the serialized defaults), whose result must parse into [`SettingsFile`] and
//! pass [`validate`]; only the changed keys of the file are rewritten ([`edit`]).

mod edit;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use lh_proto::{SettingsChanged, SettingsSource};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio::sync::broadcast;

/// File name inside the config directory.
pub const FILE_NAME: &str = "settings.yaml";

/// Keys the daemon reads only at start (design §7).
pub const RESTART_REQUIRED: &[&str] = &[
    "memory.engine",
    "tools.fs.enabled",
    "tools.web.enabled",
    "tools.shell.enabled",
];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SettingsFile {
    /// Model address used when a message names no model, e.g. `chatgpt/gpt-6-luna`.
    #[serde(default)]
    pub default_model: Option<String>,
    /// Agent loop limits (spec: agent-loop, "Turn limits").
    #[serde(default)]
    pub agent: AgentLimits,
    /// Built-in tools (spec: file-tools, shell-tool).
    #[serde(default)]
    pub tools: ToolSettings,
    /// Long-term memory (specs: memory-graph-store, memory-review).
    #[serde(default)]
    pub memory: MemorySettings,
    /// Memory backup to git (spec: git-backup).
    #[serde(default)]
    pub backup: BackupSettings,
    /// Memory over MCP for other agents (spec: memory-mcp-server).
    #[serde(default)]
    pub mcp: McpSettings,
    /// Dates and times (spec: temporal).
    #[serde(default)]
    pub time: TimeSettings,
    /// Optional modules (spec: module-registry).
    #[serde(default)]
    pub modules: ModulesSettings,
    /// Goal reminders (spec: settings, "Nudge settings schema"; behavior comes later).
    #[serde(default)]
    pub nudges: NudgeSettings,
    /// Cost of model usage (spec: daemon-insights, "Usage report").
    #[serde(default)]
    pub usage: UsageSettings,
    /// Telegram bot (spec: telegram-bot).
    #[serde(default)]
    pub telegram: TelegramSettings,
    /// User interface: language (spec: localization) and the desktop app's mode (spec:
    /// daemon-insights, "UI mode setting").
    #[serde(default)]
    pub ui: UiSettings,
    /// Workspace projects (spec: projects, "Projects root setting").
    #[serde(default)]
    pub projects: ProjectsSettings,
    /// File index and document search (spec: file-index).
    #[serde(default)]
    pub index: IndexSettings,
    /// Calendar refresh (spec: settings, "Calendar refresh settings").
    #[serde(default)]
    pub calendar: CalendarSettings,
    /// Conversations (spec: thread-organization, "Soft delete and purge").
    #[serde(default)]
    pub threads: ThreadsSettings,
    /// Reading aloud on request (change add-tts).
    #[serde(default)]
    pub speech: SpeechSettings,
    /// Voice input (spec: voice-input).
    #[serde(default)]
    pub voice_input: VoiceInputSettings,
}

/// `speech:` section (change add-tts).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpeechSettings {
    /// Voice for Russian text (`say -v` name, espeak-ng voice); `None`: the first Russian voice.
    pub voice: Option<String>,
    /// Voice for English text; `None`: the engine's default voice.
    pub voice_en: Option<String>,
    /// Words per minute, 80-400.
    pub rate: u32,
    /// Linux: a Piper `.onnx` voice model; Piper is used instead of espeak-ng when it exists.
    pub piper_model: Option<String>,
}

impl Default for SpeechSettings {
    fn default() -> Self {
        SpeechSettings {
            voice: None,
            voice_en: None,
            rate: lh_platform::speech::DEFAULT_RATE,
            piper_model: None,
        }
    }
}

/// `voice_input:` section (change add-voice-input).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceInputSettings {
    /// whisper.cpp model: `small` (default) or `medium-q5_0` («Точнее», ADR 0009).
    pub model: String,
    /// `auto` (Russian or English), `ru` or `en`.
    pub language: String,
    /// Longest recording accepted, seconds.
    pub max_seconds: u32,
    /// Unload the model after this many idle seconds.
    pub unload_after_seconds: u32,
    /// Send the dictated text at once instead of leaving it in the field (change
    /// simplify-voice-ux; the desktop app reads it).
    pub auto_send: bool,
}

impl Default for VoiceInputSettings {
    fn default() -> Self {
        VoiceInputSettings {
            model: "small".into(),
            language: "auto".into(),
            max_seconds: 300,
            unload_after_seconds: 60,
            auto_send: false,
        }
    }
}

/// `threads:` section (change add-chat-organization).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ThreadsSettings {
    /// Days a deleted thread can be restored before it is purged.
    pub keep_deleted_days: u32,
}

impl Default for ThreadsSettings {
    fn default() -> Self {
        ThreadsSettings {
            keep_deleted_days: 30,
        }
    }
}

/// `calendar:` section (add-calendar-live-updates design §5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CalendarSettings {
    /// CalDAV: poll interval and cache freshness, minutes.
    pub refresh_minutes: u32,
    /// EventKit: cache freshness and fallback re-read, minutes (change notifications cover
    /// the rest).
    pub eventkit_refresh_minutes: u32,
}

impl Default for CalendarSettings {
    fn default() -> Self {
        CalendarSettings {
            refresh_minutes: 2,
            eventkit_refresh_minutes: 15,
        }
    }
}

/// `projects:` section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectsSettings {
    /// Parent folder of new projects (`~` is the home directory).
    pub root: String,
}

impl Default for ProjectsSettings {
    fn default() -> Self {
        ProjectsSettings {
            root: "~/Projects".into(),
        }
    }
}

/// `index:` section (spec: file-index, "Index settings").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IndexSettings {
    /// Index documents at all (default on).
    pub enabled: bool,
    /// Folders to index besides the workspace project folders (`~` is the home folder).
    pub roots: Vec<String>,
    /// Largest file indexed, in MiB.
    pub max_file_mb: u64,
    /// Index hidden files and folders too.
    pub include_hidden: bool,
    /// Watch the folders and re-index changed files (default on).
    pub watch: bool,
}

impl Default for IndexSettings {
    fn default() -> Self {
        IndexSettings {
            enabled: true,
            roots: vec![],
            max_file_mb: 50,
            include_hidden: false,
            watch: true,
        }
    }
}

/// `ui:` section.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiSettings {
    /// Language of the texts the daemon writes for people (`ru` or `en`, default `ru`).
    pub language: lh_core::i18n::Lang,
    /// How the desktop app shows itself.
    pub mode: UiMode,
}

/// Simple or Extended mode of the desktop app (docs/design/ui-research.md §5).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiMode {
    #[default]
    Simple,
    Extended,
}

/// `usage:` section.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct UsageSettings {
    /// Prices per model address, USD per million tokens:
    /// `{"openrouter/mistral-nemo": {"input": 0.02, "output": 0.04}}`.
    pub prices: Option<serde_json::Value>,
}

/// USD per million input and output tokens of one model.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Price {
    pub input: f64,
    pub output: f64,
}

impl UsageSettings {
    /// The valid prices (invalid entries are rejected by [`validate`] before they are saved).
    pub fn price_table(&self) -> std::collections::HashMap<String, Price> {
        self.prices
            .as_ref()
            .and_then(|v| v.as_object())
            .map(|o| {
                o.iter()
                    .filter_map(|(k, v)| parse_price(v).ok().map(|p| (k.clone(), p)))
                    .collect()
            })
            .unwrap_or_default()
    }
}

fn parse_price(v: &serde_json::Value) -> Result<Price, String> {
    let o = v
        .as_object()
        .ok_or("expected {\"input\": <USD per 1M tokens>, \"output\": <USD per 1M tokens>}")?;
    if let Some(k) = o.keys().find(|k| *k != "input" && *k != "output") {
        return Err(format!(
            "unknown price field `{k}`; expected input and output"
        ));
    }
    let num = |k: &str| -> Result<f64, String> {
        match o.get(k) {
            None => Ok(0.0),
            Some(x) => x
                .as_f64()
                .filter(|n| n.is_finite() && *n >= 0.0)
                .ok_or_else(|| format!("`{k}` must be a number ≥ 0 (USD per million tokens)")),
        }
    };
    Ok(Price {
        input: num("input")?,
        output: num("output")?,
    })
}

/// `telegram:` section. The bot token is the secret `telegram`, the owner chat is in `lh.db`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TelegramSettings {
    /// Poll the Bot API (`lh telegram pair` turns it on).
    pub enabled: bool,
}

/// `modules:` section. Each module is `{enabled, <part>: bool...}` (read generically by
/// `crate::modules`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModulesSettings {
    pub productivity: ProductivitySettings,
}

/// `modules.productivity`: "Productivity and goals" (concept §5.13), off by default.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProductivitySettings {
    pub enabled: bool,
    /// Part `goals` (goals, goal reminders).
    pub goals: bool,
    /// Part `weekly_review`.
    pub weekly_review: bool,
    /// Model that clarifies Inbox items (add-tasks-clarify); `default_model` when unset.
    // serialized as null so the key exists in the schema (PATCH / `lh settings set`)
    #[serde(default)]
    pub clarify_model: Option<String>,
    /// Local time `HH:MM` of the morning brief (add-daily-brief); the end of the quiet hours
    /// when unset or inside them.
    // serialized as null so the key exists in the schema (PATCH / `lh settings set`)
    #[serde(default)]
    pub brief_time: Option<String>,
    /// Model that phrases the brief; `default_model` when unset.
    // serialized as null so the key exists in the schema (PATCH / `lh settings set`)
    #[serde(default)]
    pub brief_model: Option<String>,
    /// Day of the weekly review (add-tasks-weekly-review).
    pub review_day: Weekday,
    /// Local time `HH:MM` of the weekly review; a time inside the quiet hours moves to their
    /// end.
    pub review_time: String,
}

impl Default for ProductivitySettings {
    fn default() -> Self {
        ProductivitySettings {
            enabled: false,
            goals: true,
            weekly_review: true,
            clarify_model: None,
            brief_time: None,
            brief_model: None,
            review_day: Weekday::Sun,
            review_time: "18:00".into(),
        }
    }
}

/// Tone of goal reminders (concept §5.15).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    #[default]
    Neutral,
    Supportive,
    Business,
    Coach,
}

/// How often to remind about a goal without movement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StalledFrequency {
    #[default]
    ReviewOnly,
    Weekly,
    Every3Days,
    Daily,
}

/// Reminders of dated actions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionReminders {
    Off,
    #[default]
    AtTime,
    /// `action_lead_min` minutes before.
    Before,
}

/// Where reminders go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    App,
    Push,
    Telegram,
    Brief,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

/// What to do when reminders are ignored.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WhenIgnored {
    #[default]
    Nothing,
    /// After 2 skipped reminders suggest pausing or revising the goal.
    SuggestPause,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReflectionFormat {
    /// 3 questions.
    #[default]
    Short,
    Full,
}

/// `nudges.quiet_hours`: no reminders between `from` and `to` (local time, may cross midnight).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuietHours {
    pub from: String,
    pub to: String,
}

impl Default for QuietHours {
    fn default() -> Self {
        QuietHours {
            from: "21:00".into(),
            to: "09:00".into(),
        }
    }
}

/// `nudges.reflection`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reflection {
    /// `framework` (the goal's framework decides) or an RRULE such as `FREQ=WEEKLY;BYDAY=FR`.
    pub cadence: String,
    pub format: ReflectionFormat,
}

impl Default for Reflection {
    fn default() -> Self {
        Reflection {
            cadence: "framework".into(),
            format: ReflectionFormat::Short,
        }
    }
}

/// `nudges:` section (concept §5.15 table).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct NudgeSettings {
    pub tone: Tone,
    /// A goal is "without movement" after this many days without closed actions or KR updates.
    pub stalled_after_days: u32,
    pub stalled_frequency: StalledFrequency,
    pub action_reminders: ActionReminders,
    /// Lead time for `action_reminders: before`.
    pub action_lead_min: u32,
    pub channels: Vec<Channel>,
    pub quiet_hours: QuietHours,
    /// Days with only the morning brief.
    pub quiet_days: Vec<Weekday>,
    /// Most reminders per day over all goals.
    pub daily_limit: u32,
    pub when_ignored: WhenIgnored,
    pub reflection: Reflection,
    /// Hours a week for planned work; the plan marks weeks above it (change add-gantt).
    pub weekly_capacity_h: u32,
}

impl Default for NudgeSettings {
    fn default() -> Self {
        NudgeSettings {
            tone: Tone::Neutral,
            stalled_after_days: 7,
            stalled_frequency: StalledFrequency::ReviewOnly,
            action_reminders: ActionReminders::AtTime,
            action_lead_min: 15,
            channels: vec![Channel::App, Channel::Brief],
            quiet_hours: QuietHours::default(),
            quiet_days: vec![Weekday::Sat, Weekday::Sun],
            daily_limit: 3,
            when_ignored: WhenIgnored::Nothing,
            reflection: Reflection::default(),
            weekly_capacity_h: 30,
        }
    }
}

/// `time:` section of `settings.yaml`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimeSettings {
    /// The user's IANA time zone (default: the system zone).
    pub tz: Option<String>,
    /// Resolver preferences: `part_of_day: {evening: "20:00"}`, `week_start: sun`,
    /// `working_hours: ["10:00", "19:00"]`, `deadline_time`, `end_of_week_day`, `day_hours`.
    pub prefs: Option<serde_json::Value>,
}

/// `mcp:` section of `settings.yaml`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct McpSettings {
    /// List `memory_propose` and accept proposals from MCP clients as review candidates
    /// (default off).
    pub allow_propose: bool,
}

/// `backup:` section of `settings.yaml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackupSettings {
    /// Commit memory changes automatically (default on; the repository stays local until a
    /// remote is set).
    pub enabled: bool,
    /// Quiet period after the last memory change before the commit, in seconds.
    pub debounce_s: u64,
    /// Export private facts too (default off).
    pub include_private: bool,
    /// Retry a failed push after this many seconds.
    pub retry_s: u64,
}

impl Default for BackupSettings {
    fn default() -> Self {
        BackupSettings {
            enabled: true,
            debounce_s: 300,
            include_private: false,
            retry_s: 600,
        }
    }
}

/// Memory storage engine (read at daemon start).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemoryEngine {
    /// Relate, `memory/user.rl` (ADR 0002).
    #[default]
    Relate,
    /// SQLite, `memory/memory.db` (fallback).
    Sqlite,
}

impl MemoryEngine {
    pub fn as_str(self) -> &'static str {
        match self {
            MemoryEngine::Relate => "relate",
            MemoryEngine::Sqlite => "sqlite",
        }
    }
}

/// `memory:` section of `settings.yaml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MemorySettings {
    pub engine: MemoryEngine,
    /// Propose facts from finished turns into the review queue (default on).
    pub extract: bool,
    /// Model for extraction; default: `default_model`.
    pub extract_model: Option<String>,
    /// Token budget of the memory block added to each model call (spec: memory-retrieval).
    pub context_tokens: usize,
}

impl Default for MemorySettings {
    fn default() -> Self {
        MemorySettings {
            engine: MemoryEngine::Relate,
            extract: true,
            extract_model: None,
            context_tokens: lh_memory::context::DEFAULT_BUDGET,
        }
    }
}

/// `tools:` section of `settings.yaml`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolSettings {
    pub fs: FsSettings,
    pub web: Toggle,
    pub shell: ShellSettings,
}

/// `tools.fs`: file tools and the folders they may touch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FsSettings {
    /// Register `fs_*` tools (read at daemon start).
    pub enabled: bool,
    /// Root folders (`~` allowed). `None`: the defaults from `lh_platform::paths::default_roots`.
    pub roots: Option<Vec<String>>,
}

impl Default for FsSettings {
    fn default() -> Self {
        FsSettings {
            enabled: true,
            roots: None,
        }
    }
}

/// An `enabled` flag (read at daemon start).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Toggle {
    pub enabled: bool,
}

impl Default for Toggle {
    fn default() -> Self {
        Toggle { enabled: true }
    }
}

/// `tools.shell`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShellSettings {
    /// Register `shell_run` (read at daemon start).
    pub enabled: bool,
    /// Allow network access inside the sandbox (default off).
    pub network: bool,
}

impl Default for ShellSettings {
    fn default() -> Self {
        ShellSettings {
            enabled: true,
            network: false,
        }
    }
}

/// `agent:` section of `settings.yaml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentLimits {
    /// Model calls per turn.
    pub max_steps: u32,
    /// Wall time of a turn in seconds, not counting time waiting for approvals.
    pub max_turn_seconds: u64,
    /// Input + output tokens over all model calls of a turn.
    pub max_turn_tokens: u64,
}

impl Default for AgentLimits {
    fn default() -> Self {
        AgentLimits {
            max_steps: 25,
            max_turn_seconds: 600,
            max_turn_tokens: 200_000,
        }
    }
}

type Stamp = Option<(SystemTime, u64)>;

struct State {
    stamp: Stamp,
    file: SettingsFile,
}

struct Inner {
    path: PathBuf,
    state: Mutex<State>,
    events: broadcast::Sender<SettingsChanged>,
}

/// The live settings of one config directory (cheap to clone; clones share state and events).
#[derive(Clone)]
pub struct Settings(Arc<Inner>);

/// One changed key with its effective values before and after.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub key: String,
    pub old: Value,
    pub new: Value,
}

/// A validated change not yet written.
#[derive(Debug, Clone)]
pub struct Preview {
    pub changes: Vec<Change>,
    pub file: SettingsFile,
    text: String,
    old_text: String,
}

/// An applied change.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Applied {
    pub keys: Vec<String>,
    pub restart_required: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PatchError {
    /// The patch is wrong (unknown key, wrong type, value out of range): 400.
    Invalid(String),
    /// The file cannot be read, parsed or written: 500.
    Write(String),
}

impl std::fmt::Display for PatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PatchError::Invalid(m) | PatchError::Write(m) => f.write_str(m),
        }
    }
}

fn stamp(path: &Path) -> Stamp {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// The settings in the file; a missing or empty file is the defaults, an unreadable or invalid
/// one an error.
fn try_parse(path: &Path) -> Result<SettingsFile, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(SettingsFile::default()),
        Err(e) => return Err(format!("cannot read settings: {e}")),
    };
    if text.trim().is_empty() {
        return Ok(SettingsFile::default());
    }
    serde_norway::from_str::<SettingsFile>(&text).map_err(|e| format!("invalid settings: {e}"))
}

/// [`try_parse`] at start: an invalid file means the defaults.
fn parse(path: &Path) -> SettingsFile {
    try_parse(path).unwrap_or_else(|e| {
        tracing::warn!(file = %path.display(), "{e}; using the defaults");
        SettingsFile::default()
    })
}

/// The settings as a JSON document (every key present; unset options are `null`).
pub fn to_doc(s: &SettingsFile) -> Value {
    serde_json::to_value(s).expect("settings serialize")
}

/// The value at a dotted key, e.g. `modules.productivity.enabled`.
pub fn get_path<'a>(doc: &'a Value, key: &str) -> Option<&'a Value> {
    key.split('.').try_fold(doc, |v, k| v.as_object()?.get(k))
}

/// Dotted keys whose values differ between two documents (leaf-wise; arrays compared whole).
pub fn diff_keys(a: &Value, b: &Value) -> Vec<String> {
    fn walk(a: &Value, b: &Value, path: &str, out: &mut Vec<String>) {
        match (a, b) {
            (Value::Object(x), Value::Object(y)) => {
                let mut keys: Vec<&String> = x.keys().chain(y.keys()).collect();
                keys.sort();
                keys.dedup();
                for k in keys {
                    let p = if path.is_empty() {
                        k.clone()
                    } else {
                        format!("{path}.{k}")
                    };
                    walk(
                        x.get(k).unwrap_or(&Value::Null),
                        y.get(k).unwrap_or(&Value::Null),
                        &p,
                        out,
                    );
                }
            }
            _ if a != b => out.push(path.to_string()),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(a, b, "", &mut out);
    out
}

/// The leaves of a merge patch, checked against the schema (`defaults`): every key must exist;
/// below a `null` default (optional or free-form value) the typed parse decides.
fn leaves(patch: &Value, defaults: &Value) -> Result<Vec<(Vec<String>, Value)>, String> {
    fn walk(
        p: &Map<String, Value>,
        d: &Value,
        path: &[String],
        out: &mut Vec<(Vec<String>, Value)>,
    ) -> Result<(), String> {
        for (k, v) in p {
            let mut full = path.to_vec();
            full.push(k.clone());
            let Some(dk) = d.as_object().and_then(|o| o.get(k)) else {
                return Err(format!("unknown settings key `{}`", full.join(".")));
            };
            match (v, dk) {
                (Value::Object(sub), Value::Object(_)) => walk(sub, dk, &full, out)?,
                _ => out.push((full, v.clone())),
            }
        }
        Ok(())
    }
    let Value::Object(p) = patch else {
        return Err(
            "the body must be a JSON object: a merge patch of the settings document".to_string(),
        );
    };
    let mut out = Vec::new();
    walk(p, defaults, &[], &mut out)?;
    Ok(out)
}

/// RFC 7396 merge of `patch` into `target`: objects merge member-wise, `null` removes a member,
/// anything else replaces.
fn merge_patch(target: &mut Value, patch: &Value) {
    let Value::Object(p) = patch else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    let t = target.as_object_mut().expect("object");
    for (k, v) in p {
        if v.is_null() {
            t.remove(k);
        } else {
            merge_patch(t.entry(k.clone()).or_insert(Value::Null), v);
        }
    }
}

fn value_at<'a>(doc: &'a Value, path: &[String]) -> Option<&'a Value> {
    path.iter().try_fold(doc, |v, k| v.as_object()?.get(k))
}

/// Set (or, for `null`, remove) a leaf in a raw document; parents left empty are removed.
fn apply_leaf(doc: &mut Value, path: &[String], value: &Value) {
    if !doc.is_object() {
        *doc = Value::Object(Map::new());
    }
    let obj = doc.as_object_mut().expect("object");
    let (first, rest) = path.split_first().expect("non-empty path");
    if rest.is_empty() {
        match value {
            Value::Null => {
                obj.remove(first);
            }
            // a free-form object (e.g. `time.prefs`) is merged, not replaced (RFC 7396)
            Value::Object(_) => merge_patch(obj.entry(first.clone()).or_insert(Value::Null), value),
            v => {
                obj.insert(first.clone(), v.clone());
            }
        }
        return;
    }
    if value.is_null() && !obj.contains_key(first) {
        return;
    }
    let child = obj.entry(first.clone()).or_insert(Value::Null);
    apply_leaf(child, rest, value);
    if child.as_object().is_some_and(Map::is_empty) {
        obj.remove(first);
    }
}

fn hhmm(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 5
        && b[2] == b':'
        && s[..2].parse::<u8>().is_ok_and(|h| h < 24)
        && s[3..].parse::<u8>().is_ok_and(|m| m < 60)
        && b[..2].iter().chain(&b[3..]).all(u8::is_ascii_digit)
}

/// Value checks the types cannot express: `(key, message)` for each problem.
pub fn validate(s: &SettingsFile) -> Vec<(String, String)> {
    let mut e = Vec::new();
    let mut bad = |k: &str, m: String| e.push((k.to_string(), m));
    if let Some(m) = &s.default_model {
        let ok = m
            .split_once('/')
            .is_some_and(|(p, n)| !p.trim().is_empty() && !n.trim().is_empty());
        if !ok {
            bad(
                "default_model",
                format!("invalid model address `{m}`; expected <provider>/<model>"),
            );
        }
    }
    let range = |v: u64, lo: u64, hi: u64| v >= lo && v <= hi;
    let a = &s.agent;
    if !range(a.max_steps.into(), 1, 1000) {
        bad("agent.max_steps", "must be between 1 and 1000".into());
    }
    if !range(a.max_turn_seconds, 1, 86_400) {
        bad(
            "agent.max_turn_seconds",
            "must be between 1 and 86400".into(),
        );
    }
    if a.max_turn_tokens < 1000 {
        bad("agent.max_turn_tokens", "must be at least 1000".into());
    }
    if s.memory.context_tokens > 100_000 {
        bad("memory.context_tokens", "must be at most 100000".into());
    }
    if s.backup.debounce_s == 0 {
        bad("backup.debounce_s", "must be at least 1".into());
    }
    if s.backup.retry_s == 0 {
        bad("backup.retry_s", "must be at least 1".into());
    }
    for r in &s.index.roots {
        let r = r.trim();
        if !(r.starts_with('/') || r == "~" || r.starts_with("~/")) {
            bad(
                "index.roots",
                format!("`{r}` must be an absolute path or start with ~/"),
            );
        }
    }
    if !(1..=1024).contains(&s.index.max_file_mb) {
        bad("index.max_file_mb", "must be between 1 and 1024".into());
    }
    let root = s.projects.root.trim();
    if !(root.starts_with('/') || root == "~" || root.starts_with("~/")) {
        bad(
            "projects.root",
            "must be an absolute path or start with ~/".into(),
        );
    }
    if let Some(tz) = &s.time.tz
        && jiff::tz::TimeZone::get(tz).is_err()
    {
        bad(
            "time.tz",
            format!("unknown time zone `{tz}`; expected an IANA name such as Europe/Moscow"),
        );
    }
    if let Some(p) = &s.time.prefs
        && let Err(m) = lh_time::Prefs::default().apply_json(p)
    {
        bad("time.prefs", m);
    }
    let n = &s.nudges;
    if !range(n.stalled_after_days.into(), 1, 365) {
        bad(
            "nudges.stalled_after_days",
            "must be between 1 and 365".into(),
        );
    }
    if !range(n.action_lead_min.into(), 1, 1440) {
        bad(
            "nudges.action_lead_min",
            "must be between 1 and 1440".into(),
        );
    }
    if n.daily_limit > 50 {
        bad("nudges.daily_limit", "must be between 0 and 50".into());
    }
    if !range(n.weekly_capacity_h.into(), 1, 120) {
        bad(
            "nudges.weekly_capacity_h",
            "must be between 1 and 120".into(),
        );
    }
    for (k, v) in [
        ("nudges.quiet_hours.from", &n.quiet_hours.from),
        ("nudges.quiet_hours.to", &n.quiet_hours.to),
    ] {
        if !hhmm(v) {
            bad(k, format!("bad time `{v}`, expected HH:MM (00:00-23:59)"));
        }
    }
    if let Some(p) = &s.usage.prices {
        match p.as_object() {
            None => bad(
                "usage.prices",
                "must be a map of model address to {input, output}".into(),
            ),
            Some(o) => {
                for (k, v) in o {
                    if !k
                        .split_once('/')
                        .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
                    {
                        bad(
                            "usage.prices",
                            format!("invalid model address `{k}`; expected <provider>/<model>"),
                        );
                    }
                    if let Err(m) = parse_price(v) {
                        bad("usage.prices", format!("{k}: {m}"));
                    }
                }
            }
        }
    }
    if let Some(t) = &s.modules.productivity.brief_time
        && !hhmm(t)
    {
        bad(
            "modules.productivity.brief_time",
            format!("bad time `{t}`, expected HH:MM (00:00-23:59)"),
        );
    }
    let rt = &s.modules.productivity.review_time;
    if !hhmm(rt) {
        bad(
            "modules.productivity.review_time",
            format!("bad time `{rt}`, expected HH:MM (00:00-23:59)"),
        );
    }
    for (k, v) in [
        ("calendar.refresh_minutes", s.calendar.refresh_minutes),
        (
            "calendar.eventkit_refresh_minutes",
            s.calendar.eventkit_refresh_minutes,
        ),
    ] {
        if !(1..=1440).contains(&v) {
            bad(k, format!("{v} must be between 1 and 1440 minutes"));
        }
    }
    {
        use lh_platform::speech::{MAX_RATE, MIN_RATE};
        if !(MIN_RATE..=MAX_RATE).contains(&s.speech.rate) {
            bad(
                "speech.rate",
                format!(
                    "{} must be between {MIN_RATE} and {MAX_RATE} words per minute",
                    s.speech.rate
                ),
            );
        }
    }
    if !(1..=365).contains(&s.threads.keep_deleted_days) {
        bad(
            "threads.keep_deleted_days",
            format!(
                "{} must be between 1 and 365 days",
                s.threads.keep_deleted_days
            ),
        );
    }
    let v = &s.voice_input;
    if lh_voice::models::find(&v.model).is_none() {
        bad(
            "voice_input.model",
            format!("unknown model `{}`; use small or medium-q5_0", v.model),
        );
    }
    if lh_voice::Language::parse(&v.language).is_none() {
        bad(
            "voice_input.language",
            format!("`{}` must be auto, ru or en", v.language),
        );
    }
    if !(5..=1800).contains(&v.max_seconds) {
        bad(
            "voice_input.max_seconds",
            format!("{} must be between 5 and 1800 seconds", v.max_seconds),
        );
    }
    if !(1..=86_400).contains(&v.unload_after_seconds) {
        bad(
            "voice_input.unload_after_seconds",
            format!(
                "{} must be between 1 and 86400 seconds",
                v.unload_after_seconds
            ),
        );
    }
    let c = n.reflection.cadence.trim();
    if c != "framework" && !c.starts_with("FREQ=") {
        bad(
            "nudges.reflection.cadence",
            format!("`{c}` must be `framework` or an RRULE such as FREQ=WEEKLY;BYDAY=FR"),
        );
    }
    e
}

fn related(a: &str, b: &str) -> bool {
    a == b || a.starts_with(&format!("{b}.")) || b.starts_with(&format!("{a}."))
}

impl Settings {
    /// Read `<config_dir>/settings.yaml` now (missing file = defaults).
    pub fn load(config_dir: &Path) -> Settings {
        let path = config_dir.join(FILE_NAME);
        let state = State {
            stamp: stamp(&path),
            file: parse(&path),
        };
        Settings(Arc::new(Inner {
            path,
            state: Mutex::new(state),
            events: broadcast::channel(64).0,
        }))
    }

    pub fn path(&self) -> &Path {
        &self.0.path
    }

    /// Change events (API writes, and file edits noticed by [`Settings::current`]).
    pub fn subscribe(&self) -> broadcast::Receiver<SettingsChanged> {
        self.0.events.subscribe()
    }

    /// Current settings, re-read when the file changed since the last read.
    pub fn current(&self) -> SettingsFile {
        let now = stamp(&self.0.path);
        let mut s = self.0.state.lock().expect("settings");
        if s.stamp != now {
            // A broken edit (half-saved file, typo) keeps the last good settings instead of
            // falling back to the defaults, which could widen e.g. `tools.fs.roots`.
            let new = match try_parse(&self.0.path) {
                Ok(new) => new,
                Err(e) => {
                    tracing::warn!(file = %self.0.path.display(), "{e}; keeping the last good settings");
                    s.stamp = now;
                    return s.file.clone();
                }
            };
            let keys = diff_keys(&to_doc(&s.file), &to_doc(&new));
            *s = State {
                stamp: now,
                file: new,
            };
            tracing::info!(file = %self.0.path.display(), "settings reloaded");
            if !keys.is_empty() {
                let restart_required = restart_keys(&keys);
                let _ = self.0.events.send(SettingsChanged {
                    keys,
                    source: SettingsSource::File,
                    restart_required,
                });
            }
        }
        s.file.clone()
    }

    /// The effective settings document.
    pub fn effective(&self) -> Value {
        to_doc(&self.current())
    }

    /// `ui.language`: the language of user-facing texts (spec: localization).
    pub fn lang(&self) -> lh_core::i18n::Lang {
        self.current().ui.language
    }

    pub fn default_model(&self) -> Option<String> {
        self.current()
            .default_model
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty())
    }

    /// Write `default_model` into `settings.yaml`, keeping the rest of the file as it is.
    pub fn set_default_model(&self, model: &str) -> Result<(), String> {
        self.patch(&serde_json::json!({ "default_model": model }), &|_| Ok(()))
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Validate a merge patch and compute the new file text without writing it.
    /// `extra` adds checks that need the daemon (e.g. the model provider exists).
    pub fn preview(
        &self,
        patch: &Value,
        extra: &dyn Fn(&SettingsFile) -> Result<(), String>,
    ) -> Result<Preview, PatchError> {
        let _guard = self.0.state.lock().expect("settings");
        self.preview_locked(patch, extra)
    }

    fn preview_locked(
        &self,
        patch: &Value,
        extra: &dyn Fn(&SettingsFile) -> Result<(), String>,
    ) -> Result<Preview, PatchError> {
        let path = &self.0.path;
        let old_text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => {
                return Err(PatchError::Write(format!(
                    "cannot read {}: {e}",
                    path.display()
                )));
            }
        };
        let not_valid = |e: String| {
            PatchError::Write(format!(
                "{} is not valid settings YAML ({e}); fix it first",
                path.display()
            ))
        };
        let (raw_old, old) = if old_text.trim().is_empty() {
            (Value::Object(Map::new()), SettingsFile::default())
        } else {
            let raw: Value =
                serde_norway::from_str(&old_text).map_err(|e| not_valid(e.to_string()))?;
            let raw = match raw {
                Value::Null => Value::Object(Map::new()),
                Value::Object(_) => raw,
                _ => return Err(not_valid("not a mapping".into())),
            };
            let typed: SettingsFile =
                serde_norway::from_str(&old_text).map_err(|e| not_valid(e.to_string()))?;
            (raw, typed)
        };
        let leaves =
            leaves(patch, &to_doc(&SettingsFile::default())).map_err(PatchError::Invalid)?;
        let mut raw_new = raw_old.clone();
        for (p, v) in &leaves {
            apply_leaf(&mut raw_new, p, v);
        }
        let new: SettingsFile = match serde_json::from_value(raw_new.clone()) {
            Ok(s) => s,
            Err(e) => {
                // name the key: the first leaf that fails on its own
                for (p, v) in &leaves {
                    let mut one = raw_old.clone();
                    apply_leaf(&mut one, p, v);
                    if let Err(e1) = serde_json::from_value::<SettingsFile>(one) {
                        return Err(PatchError::Invalid(format!("`{}`: {e1}", p.join("."))));
                    }
                }
                return Err(PatchError::Invalid(e.to_string()));
            }
        };
        // a merged free-form object is written as its merged value
        let leaves: Vec<(Vec<String>, Value)> = leaves
            .into_iter()
            .map(|(p, v)| match v {
                Value::Object(_) => {
                    let merged = value_at(&raw_new, &p).cloned().unwrap_or(Value::Null);
                    (p, merged)
                }
                v => (p, v),
            })
            .collect();
        let keys: Vec<String> = leaves.iter().map(|(p, _)| p.join(".")).collect();
        if let Some((k, m)) = validate(&new)
            .into_iter()
            .find(|(k, _)| keys.iter().any(|l| related(k, l)))
        {
            return Err(PatchError::Invalid(format!("`{k}`: {m}")));
        }
        extra(&new).map_err(PatchError::Invalid)?;
        let text = edited_text(&old_text, &leaves, &raw_new, path);
        let (a, b) = (to_doc(&old), to_doc(&new));
        let changes = diff_keys(&a, &b)
            .into_iter()
            .map(|key| Change {
                old: get_path(&a, &key).cloned().unwrap_or(Value::Null),
                new: get_path(&b, &key).cloned().unwrap_or(Value::Null),
                key,
            })
            .collect();
        Ok(Preview {
            changes,
            file: new,
            text,
            old_text,
        })
    }

    /// Validate, write the changed keys and publish a `settings_changed` event (source `api`).
    pub fn patch(
        &self,
        patch: &Value,
        extra: &dyn Fn(&SettingsFile) -> Result<(), String>,
    ) -> Result<Applied, PatchError> {
        let mut s = self.0.state.lock().expect("settings");
        let p = self.preview_locked(patch, extra)?;
        let path = &self.0.path;
        if p.text != p.old_text {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|e| {
                    PatchError::Write(format!("cannot create {}: {e}", dir.display()))
                })?;
            }
            lh_platform::fs::write_private(path, p.text.as_bytes())
                .map_err(|e| PatchError::Write(format!("cannot write {}: {e}", path.display())))?;
        }
        let keys: Vec<String> = p.changes.into_iter().map(|c| c.key).collect();
        // Changes the file made since the last read are reported with this event.
        let mut all = diff_keys(&to_doc(&s.file), &to_doc(&p.file));
        all.retain(|k| !keys.contains(k));
        all.splice(0..0, keys.iter().cloned());
        *s = State {
            stamp: stamp(path),
            file: p.file,
        };
        let restart_required = restart_keys(&keys);
        if !all.is_empty() {
            tracing::info!(file = %path.display(), keys = ?all, "settings changed");
            let _ = self.0.events.send(SettingsChanged {
                keys: all,
                source: SettingsSource::Api,
                restart_required: restart_required.clone(),
            });
        }
        Ok(Applied {
            keys,
            restart_required,
        })
    }
}

fn restart_keys(keys: &[String]) -> Vec<String> {
    keys.iter()
        .filter(|k| RESTART_REQUIRED.iter().any(|r| related(k, r)))
        .cloned()
        .collect()
}

/// The new file text: line edits of `old` per leaf, verified against `expected`; a rewrite
/// from the data when the layout cannot be edited in place.
fn edited_text(
    old: &str,
    leaves: &[(Vec<String>, Value)],
    expected: &Value,
    path: &Path,
) -> String {
    let normalize = |v: Value| match v {
        Value::Null => Value::Object(Map::new()),
        v => v,
    };
    let mut text = Some(old.to_string());
    for (p, v) in leaves {
        let keys: Vec<&str> = p.iter().map(String::as_str).collect();
        text = text.and_then(|t| {
            if v.is_null() {
                edit::remove(&t, &keys)
            } else {
                edit::set(&t, &keys, v)
            }
        });
    }
    if let Some(t) = text {
        let ok = if t.trim().is_empty() {
            expected.as_object().is_some_and(Map::is_empty)
        } else {
            serde_norway::from_str::<Value>(&t).is_ok_and(|v| normalize(v) == *expected)
        };
        if ok {
            return t;
        }
    }
    tracing::warn!(file = %path.display(), "settings layout not editable in place; rewriting it without comments");
    if expected.as_object().is_some_and(Map::is_empty) {
        String::new()
    } else {
        serde_norway::to_string(expected).expect("yaml")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_limits_default_and_partial() {
        let t = tempfile::tempdir().unwrap();
        let s = Settings::load(t.path());
        assert_eq!(s.current().agent, AgentLimits::default());
        std::fs::write(t.path().join(FILE_NAME), "agent:\n  max_steps: 3\n").unwrap();
        let a = s.current().agent;
        assert_eq!(a.max_steps, 3);
        assert_eq!(a.max_turn_seconds, 600);
        assert_eq!(a.max_turn_tokens, 200_000);
    }

    #[test]
    fn tool_settings_default_and_partial() {
        let t = tempfile::tempdir().unwrap();
        let s = Settings::load(t.path());
        let d = s.current().tools;
        assert!(d.fs.enabled && d.web.enabled && d.shell.enabled);
        assert!(!d.shell.network);
        assert_eq!(d.fs.roots, None);
        std::fs::write(
            t.path().join(FILE_NAME),
            "tools:\n  fs:\n    roots: [\"~/Work\"]\n  shell:\n    network: true\n",
        )
        .unwrap();
        let d = s.current().tools;
        assert_eq!(d.fs.roots, Some(vec!["~/Work".to_string()]));
        assert!(d.shell.network && d.shell.enabled);
    }

    #[test]
    fn memory_settings_default_and_partial() {
        let t = tempfile::tempdir().unwrap();
        let s = Settings::load(t.path());
        assert_eq!(s.current().memory, MemorySettings::default());
        assert_eq!(s.current().memory.engine, MemoryEngine::Relate);
        std::fs::write(
            t.path().join(FILE_NAME),
            "memory:\n  engine: sqlite\n  extract: false\n",
        )
        .unwrap();
        let m = s.current().memory;
        assert_eq!(m.engine, MemoryEngine::Sqlite);
        assert!(!m.extract);
        assert_eq!(m.extract_model, None);
    }

    #[test]
    fn backup_settings_default_and_partial() {
        let t = tempfile::tempdir().unwrap();
        let s = Settings::load(t.path());
        let b = s.current().backup;
        assert!(b.enabled && !b.include_private);
        assert_eq!((b.debounce_s, b.retry_s), (300, 600));
        std::fs::write(
            t.path().join(FILE_NAME),
            "backup:\n  debounce_s: 5\n  include_private: true\n",
        )
        .unwrap();
        let b = s.current().backup;
        assert!(b.enabled && b.include_private);
        assert_eq!((b.debounce_s, b.retry_s), (5, 600));
    }

    #[test]
    fn mcp_settings_default_off() {
        let d = tempfile::tempdir().unwrap();
        let s = Settings::load(d.path());
        assert!(!s.current().mcp.allow_propose);
        std::fs::write(d.path().join(FILE_NAME), "mcp:\n  allow_propose: true\n").unwrap();
        assert!(Settings::load(d.path()).current().mcp.allow_propose);
    }

    #[test]
    fn missing_file_means_no_default() {
        let t = tempfile::tempdir().unwrap();
        assert_eq!(Settings::load(t.path()).default_model(), None);
    }

    #[test]
    fn reload_on_change() {
        let t = tempfile::tempdir().unwrap();
        let s = Settings::load(t.path());
        std::fs::write(t.path().join(FILE_NAME), "default_model: a/b\n").unwrap();
        assert_eq!(s.default_model().as_deref(), Some("a/b"));
        std::fs::write(t.path().join(FILE_NAME), "default_model: c/longer\n").unwrap();
        assert_eq!(s.default_model().as_deref(), Some("c/longer"));
    }

    #[test]
    fn set_default_model_keeps_the_rest() {
        let t = tempfile::tempdir().unwrap();
        let s = Settings::load(t.path());
        s.set_default_model("a/b").unwrap();
        assert_eq!(s.default_model().as_deref(), Some("a/b"));
        let p = t.path().join(FILE_NAME);
        std::fs::write(
            &p,
            "# my settings\nagent:\n  max_steps: 3\ndefault_model: x/y # old\n",
        )
        .unwrap();
        s.set_default_model("chatgpt/gpt-6-luna").unwrap();
        let text = std::fs::read_to_string(&p).unwrap();
        assert_eq!(
            text,
            "# my settings\nagent:\n  max_steps: 3\ndefault_model: \"chatgpt/gpt-6-luna\"\n"
        );
        assert_eq!(s.current().agent.max_steps, 3);
        // an invalid file is left alone
        std::fs::write(&p, "default_model: [").unwrap();
        assert!(s.set_default_model("a/b").is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "default_model: [");
    }

    #[test]
    fn invalid_yaml_is_ignored() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join(FILE_NAME), "default_model: [").unwrap();
        assert_eq!(Settings::load(t.path()).default_model(), None);
    }

    /// settings "Broken edit keeps the last good settings".
    #[test]
    fn broken_edit_keeps_the_last_good_settings() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join(FILE_NAME);
        std::fs::write(&p, "tools:\n  fs:\n    roots: [\"~/Notes\"]\n").unwrap();
        let s = Settings::load(t.path());
        let roots = Some(vec!["~/Notes".to_string()]);
        assert_eq!(s.current().tools.fs.roots, roots);
        let mut rx = s.subscribe();
        std::fs::write(&p, "tools:\n  fs:\n    roots: [\"~/Notes\"\n  oops").unwrap();
        assert_eq!(s.current().tools.fs.roots, roots);
        assert!(rx.try_recv().is_err(), "no change event for a broken edit");
        // a fixed file is read again
        std::fs::write(&p, "tools:\n  fs:\n    roots: [\"~/Work\"]\n").unwrap();
        assert_eq!(s.current().tools.fs.roots, Some(vec!["~/Work".to_string()]));
    }

    fn ok(_: &SettingsFile) -> Result<(), String> {
        Ok(())
    }

    fn invalid(s: &Settings, patch: serde_json::Value) -> String {
        match s.patch(&patch, &ok) {
            Err(PatchError::Invalid(m)) => m,
            other => panic!("expected invalid, got {other:?}"),
        }
    }

    /// settings "Defaults filled in".
    #[test]
    fn defaults_filled_in() {
        let t = tempfile::tempdir().unwrap();
        let v = Settings::load(t.path()).effective();
        assert_eq!(
            get_path(&v, "modules.productivity.enabled"),
            Some(&serde_json::json!(false))
        );
        assert_eq!(
            get_path(&v, "modules.productivity.goals"),
            Some(&serde_json::json!(true))
        );
        assert_eq!(
            get_path(&v, "nudges.tone"),
            Some(&serde_json::json!("neutral"))
        );
        assert_eq!(
            get_path(&v, "agent.max_steps"),
            Some(&serde_json::json!(25))
        );
        assert_eq!(
            get_path(&v, "default_model"),
            Some(&serde_json::Value::Null)
        );
    }

    /// settings "Nudge defaults".
    #[test]
    fn nudge_defaults() {
        let t = tempfile::tempdir().unwrap();
        let v = Settings::load(t.path()).effective();
        assert_eq!(
            v["nudges"],
            serde_json::json!({
                "tone": "neutral",
                "stalled_after_days": 7,
                "stalled_frequency": "review_only",
                "action_reminders": "at_time",
                "action_lead_min": 15,
                "channels": ["app", "brief"],
                "quiet_hours": {"from": "21:00", "to": "09:00"},
                "quiet_days": ["sat", "sun"],
                "daily_limit": 3,
                "when_ignored": "nothing",
                "reflection": {"cadence": "framework", "format": "short"},
                "weekly_capacity_h": 30
            })
        );
        std::fs::write(t.path().join(FILE_NAME), "nudges:\n  tone: coach\n").unwrap();
        let n = Settings::load(t.path()).current().nudges;
        assert_eq!(n.tone, Tone::Coach);
        assert_eq!(n.daily_limit, 3);
    }

    /// settings "Enable a module over the API" (unit level) and "Unknown key rejected".
    #[test]
    fn unknown_key_rejected() {
        let t = tempfile::tempdir().unwrap();
        let s = Settings::load(t.path());
        let m = invalid(
            &s,
            serde_json::json!({"modules": {"productivity": {"enabeld": true}}}),
        );
        assert!(m.contains("modules.productivity.enabeld"), "{m}");
        let m = invalid(&s, serde_json::json!({"nope": 1}));
        assert!(m.contains("`nope`"), "{m}");
        assert!(invalid(&s, serde_json::json!([1])).contains("JSON object"));
        assert!(!t.path().join(FILE_NAME).exists());
        let a = s
            .patch(
                &serde_json::json!({"modules": {"productivity": {"enabled": true}}}),
                &ok,
            )
            .unwrap();
        assert_eq!(a.keys, ["modules.productivity.enabled"]);
        assert!(s.current().modules.productivity.enabled);
        assert_eq!(
            std::fs::read_to_string(t.path().join(FILE_NAME)).unwrap(),
            "modules:\n  productivity:\n    enabled: true\n"
        );
    }

    /// daemon-insights "Mode saved".
    #[test]
    fn mode_saved() {
        let t = tempfile::tempdir().unwrap();
        let s = Settings::load(t.path());
        assert_eq!(s.current().ui.mode, UiMode::Simple);
        assert_eq!(
            get_path(&s.effective(), "ui.mode"),
            Some(&serde_json::json!("simple"))
        );
        s.patch(&serde_json::json!({"ui": {"mode": "extended"}}), &ok)
            .unwrap();
        assert_eq!(s.current().ui.mode, UiMode::Extended);
        let m = invalid(&s, serde_json::json!({"ui": {"mode": "expert"}}));
        assert!(m.contains("expert") || m.contains("ui"), "{m}");
        assert_eq!(Settings::load(t.path()).current().ui.mode, UiMode::Extended);
    }

    /// `ui:` holds both the language (localization) and the mode (daemon-insights); changing
    /// one keeps the other.
    #[test]
    fn ui_language_and_mode_together() {
        let t = tempfile::tempdir().unwrap();
        let s = Settings::load(t.path());
        s.patch(&serde_json::json!({"ui": {"language": "en"}}), &ok)
            .unwrap();
        s.patch(&serde_json::json!({"ui": {"mode": "extended"}}), &ok)
            .unwrap();
        let ui = Settings::load(t.path()).current().ui;
        assert_eq!(
            (ui.language, ui.mode),
            (lh_core::i18n::Lang::En, UiMode::Extended)
        );
    }

    /// daemon-insights "Invalid prices rejected"; addresses with `/` survive the YAML edit.
    #[test]
    fn invalid_prices_rejected() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join(FILE_NAME);
        let s = Settings::load(t.path());
        s.patch(
            &serde_json::json!({"usage": {"prices": {"openrouter/mistral-nemo": {"input": 0.02, "output": 0.04}}}}),
            &ok,
        )
        .unwrap();
        let before = std::fs::read_to_string(&p).unwrap();
        for bad in [
            serde_json::json!({"usage": {"prices": {"fake/a": {"input": -1}}}}),
            serde_json::json!({"usage": {"prices": {"fake/a": {"input": "cheap"}}}}),
            serde_json::json!({"usage": {"prices": {"fake/a": {"inptu": 1}}}}),
            serde_json::json!({"usage": {"prices": {"noslash": {"input": 1}}}}),
            serde_json::json!({"usage": {"prices": [1]}}),
        ] {
            let m = invalid(&s, bad.clone());
            assert!(m.contains("usage.prices"), "{bad}: {m}");
        }
        assert_eq!(std::fs::read_to_string(&p).unwrap(), before);
        let again = Settings::load(t.path()).current().usage.price_table();
        assert_eq!(
            again.get("openrouter/mistral-nemo"),
            Some(&Price {
                input: 0.02,
                output: 0.04
            })
        );
    }

    /// settings "Invalid value rejected".
    #[test]
    fn invalid_value_rejected() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join(FILE_NAME);
        std::fs::write(&p, "# mine\nnudges:\n  tone: coach\n").unwrap();
        let s = Settings::load(t.path());
        let m = invalid(&s, serde_json::json!({"nudges": {"tone": "angry"}}));
        assert!(m.contains("nudges.tone") && m.contains("angry"), "{m}");
        let m = invalid(&s, serde_json::json!({"agent": {"max_steps": 0}}));
        assert!(m.contains("agent.max_steps"), "{m}");
        let m = invalid(&s, serde_json::json!({"nudges": {"daily_limit": "lots"}}));
        assert!(m.contains("nudges.daily_limit"), "{m}");
        let m = invalid(&s, serde_json::json!({"time": {"tz": "Mars/Olympus"}}));
        assert!(m.contains("time.tz"), "{m}");
        let m = invalid(&s, serde_json::json!({"modules": {"productivity": true}}));
        assert!(m.contains("modules.productivity"), "{m}");
        let m = invalid(
            &s,
            serde_json::json!({"nudges": {"reflection": {"cadence": "often"}}}),
        );
        assert!(m.contains("nudges.reflection.cadence"), "{m}");
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            "# mine\nnudges:\n  tone: coach\n"
        );
        // the daemon's own checks
        let r = s.patch(&serde_json::json!({"default_model": "x/y"}), &|_| {
            Err("no".into())
        });
        assert_eq!(r, Err(PatchError::Invalid("no".into())));
    }

    /// settings "Invalid quiet hours rejected".
    #[test]
    fn invalid_quiet_hours_rejected() {
        let t = tempfile::tempdir().unwrap();
        let s = Settings::load(t.path());
        for bad in ["25:00", "9:00", "21:60", "xx:yy"] {
            let m = invalid(
                &s,
                serde_json::json!({"nudges": {"quiet_hours": {"from": bad}}}),
            );
            assert!(m.contains("nudges.quiet_hours.from"), "{m}");
        }
        s.patch(
            &serde_json::json!({"nudges": {"quiet_hours": {"to": "07:30"}}}),
            &ok,
        )
        .unwrap();
        let q = s.current().nudges.quiet_hours;
        assert_eq!((q.from.as_str(), q.to.as_str()), ("21:00", "07:30"));
    }

    /// weekly-review "Weekly review job": review day and time are settings.
    #[test]
    fn review_day_and_time() {
        let t = tempfile::tempdir().unwrap();
        let s = Settings::load(t.path());
        let p = s.current().modules.productivity;
        assert_eq!(
            (p.review_day, p.review_time.as_str()),
            (Weekday::Sun, "18:00")
        );
        let m = invalid(
            &s,
            serde_json::json!({"modules": {"productivity": {"review_time": "18"}}}),
        );
        assert!(m.contains("modules.productivity.review_time"), "{m}");
        s.patch(
            &serde_json::json!({"modules": {"productivity": {"review_day": "fri", "review_time": "17:00"}}}),
            &ok,
        )
        .unwrap();
        let p = s.current().modules.productivity;
        assert_eq!(
            (p.review_day, p.review_time.as_str()),
            (Weekday::Fri, "17:00")
        );
    }

    /// settings "Reset to default".
    #[test]
    fn reset_to_default() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join(FILE_NAME);
        std::fs::write(&p, "agent:\n  max_steps: 3\nnudges:\n  daily_limit: 5\n").unwrap();
        let s = Settings::load(t.path());
        assert_eq!(s.current().nudges.daily_limit, 5);
        let a = s
            .patch(&serde_json::json!({"nudges": {"daily_limit": null}}), &ok)
            .unwrap();
        assert_eq!(a.keys, ["nudges.daily_limit"]);
        assert_eq!(s.current().nudges.daily_limit, 3);
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            "agent:\n  max_steps: 3\n"
        );
    }

    /// A free-form object (`time.prefs`) is merged per RFC 7396, not replaced.
    #[test]
    fn free_form_object_is_merged() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join(FILE_NAME);
        std::fs::write(&p, "# mine\ntime:\n  prefs:\n    week_start: sun\n").unwrap();
        let s = Settings::load(t.path());
        s.patch(
            &serde_json::json!({"time": {"prefs": {"deadline_time": "17:00"}}}),
            &ok,
        )
        .unwrap();
        let prefs = s.current().time.prefs.unwrap();
        assert_eq!(
            prefs,
            serde_json::json!({"week_start": "sun", "deadline_time": "17:00"})
        );
        s.patch(
            &serde_json::json!({"time": {"prefs": {"week_start": null}}}),
            &ok,
        )
        .unwrap();
        assert_eq!(
            s.current().time.prefs.unwrap(),
            serde_json::json!({"deadline_time": "17:00"})
        );
        assert!(std::fs::read_to_string(&p).unwrap().starts_with("# mine\n"));
    }

    /// settings "Comments kept".
    #[test]
    fn comments_kept() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join(FILE_NAME);
        let before = "# My settings\nagent:\n  max_steps: 3 # fewer steps\n\n# memory\nmemory:\n  extract: false\n";
        std::fs::write(&p, before).unwrap();
        let s = Settings::load(t.path());
        s.patch(
            &serde_json::json!({"modules": {"productivity": {"enabled": true}}}),
            &ok,
        )
        .unwrap();
        let after = std::fs::read_to_string(&p).unwrap();
        assert_eq!(
            after,
            format!("{before}modules:\n  productivity:\n    enabled: true\n")
        );
        s.patch(&serde_json::json!({"agent": {"max_turn_seconds": 60}}), &ok)
            .unwrap();
        let after = std::fs::read_to_string(&p).unwrap();
        assert!(
            after.contains("  max_steps: 3 # fewer steps\n  max_turn_seconds: 60\n"),
            "{after}"
        );
        assert!(after.starts_with("# My settings\n"), "{after}");
    }

    /// Layouts the line editor does not handle are rewritten from the data.
    #[test]
    fn editor_fallback_rewrites_data() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join(FILE_NAME);
        std::fs::write(&p, "mcp: {allow_propose: true} # flow\n").unwrap();
        let s = Settings::load(t.path());
        s.patch(&serde_json::json!({"mcp": {"allow_propose": false}}), &ok)
            .unwrap();
        let after = std::fs::read_to_string(&p).unwrap();
        assert!(!after.contains("# flow"), "{after}");
        assert!(!s.current().mcp.allow_propose);
        // an invalid file is never overwritten
        std::fs::write(&p, "agent: [").unwrap();
        let r = s.patch(&serde_json::json!({"nudges": {"tone": "coach"}}), &ok);
        assert!(matches!(r, Err(PatchError::Write(_))), "{r:?}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "agent: [");
    }

    /// settings "Event after a file edit" and "Restart-required key reported" (unit level).
    #[test]
    fn events_for_file_edits_and_api() {
        let t = tempfile::tempdir().unwrap();
        let s = Settings::load(t.path());
        let mut rx = s.subscribe();
        std::fs::write(
            t.path().join(FILE_NAME),
            "modules:\n  productivity:\n    enabled: true\n",
        )
        .unwrap();
        assert!(s.current().modules.productivity.enabled);
        let ev = rx.try_recv().unwrap();
        assert_eq!(ev.keys, ["modules.productivity.enabled"]);
        assert_eq!(ev.source, SettingsSource::File);
        let a = s
            .patch(&serde_json::json!({"memory": {"engine": "sqlite"}}), &ok)
            .unwrap();
        assert_eq!(a.restart_required, ["memory.engine"]);
        let ev = rx.try_recv().unwrap();
        assert_eq!(ev.source, SettingsSource::Api);
        assert_eq!(ev.restart_required, ["memory.engine"]);
        // no change, no event
        s.patch(&serde_json::json!({"memory": {"engine": "sqlite"}}), &ok)
            .unwrap();
        assert!(rx.try_recv().is_err());
    }
}
