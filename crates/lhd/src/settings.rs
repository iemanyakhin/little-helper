//! `settings.yaml` in the config directory (spec: threads, "Default model setting").
//!
//! The file is read at start and re-read when its modification time or size changes. The check
//! is a `stat` on every read of a setting, instead of a background poll (see design.md).

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use serde::Deserialize;

/// File name inside the config directory.
pub const FILE_NAME: &str = "settings.yaml";

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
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
}

/// `time:` section of `settings.yaml`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct TimeSettings {
    /// The user's IANA time zone (default: the system zone).
    pub tz: Option<String>,
    /// Resolver preferences: `part_of_day: {evening: "20:00"}`, `week_start: sun`,
    /// `working_hours: ["10:00", "19:00"]`, `deadline_time`, `end_of_week_day`, `day_hours`.
    pub prefs: Option<serde_json::Value>,
}

/// `mcp:` section of `settings.yaml`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct McpSettings {
    /// List `memory_propose` and accept proposals from MCP clients as review candidates
    /// (default off).
    pub allow_propose: bool,
}

/// `backup:` section of `settings.yaml`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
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
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Deserialize)]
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
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ToolSettings {
    pub fs: FsSettings,
    pub web: Toggle,
    pub shell: ShellSettings,
}

/// `tools.fs`: file tools and the folders they may touch.
#[derive(Debug, Clone, PartialEq, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Deserialize)]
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
#[derive(Debug, Clone, PartialEq, Deserialize)]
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

pub struct Settings {
    path: PathBuf,
    state: Mutex<(Stamp, SettingsFile)>,
}

fn stamp(path: &Path) -> Stamp {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

fn parse(path: &Path) -> SettingsFile {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return SettingsFile::default(),
        Err(e) => {
            tracing::warn!(file = %path.display(), "cannot read settings: {e}");
            return SettingsFile::default();
        }
    };
    if text.trim().is_empty() {
        return SettingsFile::default();
    }
    match serde_norway::from_str::<SettingsFile>(&text) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(file = %path.display(), "invalid settings, ignored: {e}");
            SettingsFile::default()
        }
    }
}

impl Settings {
    /// Read `<config_dir>/settings.yaml` now (missing file = defaults).
    pub fn load(config_dir: &Path) -> Settings {
        let path = config_dir.join(FILE_NAME);
        let state = (stamp(&path), parse(&path));
        Settings {
            path,
            state: Mutex::new(state),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Current settings, re-read when the file changed since the last read.
    pub fn current(&self) -> SettingsFile {
        let now = stamp(&self.path);
        let mut s = self.state.lock().expect("settings");
        if s.0 != now {
            *s = (now, parse(&self.path));
            tracing::info!(file = %self.path.display(), "settings reloaded");
        }
        s.1.clone()
    }

    pub fn default_model(&self) -> Option<String> {
        self.current()
            .default_model
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty())
    }

    /// Write `default_model` into `settings.yaml`, keeping the rest of the file (comments
    /// included) as it is: the top-level `default_model:` line is replaced, or added first.
    /// The write is atomic (temp file + rename). An existing file that is not valid settings
    /// YAML is not touched.
    pub fn set_default_model(&self, model: &str) -> Result<(), String> {
        let mut s = self.state.lock().expect("settings");
        let old = match std::fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("cannot read {}: {e}", self.path.display())),
        };
        if !old.trim().is_empty()
            && let Err(e) = serde_norway::from_str::<SettingsFile>(&old)
        {
            return Err(format!(
                "{} is not valid settings YAML ({e}); fix it first",
                self.path.display()
            ));
        }
        let text = with_default_model(&old, model);
        let parsed: SettingsFile = serde_norway::from_str(&text)
            .map_err(|e| format!("cannot update {}: {e}", self.path.display()))?;
        if parsed.default_model.as_deref() != Some(model) {
            return Err(format!(
                "cannot update {}: default_model did not round-trip",
                self.path.display()
            ));
        }
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        }
        lh_platform::fs::write_private(&self.path, text.as_bytes())
            .map_err(|e| format!("cannot write {}: {e}", self.path.display()))?;
        *s = (stamp(&self.path), parsed);
        tracing::info!(file = %self.path.display(), default_model = model, "default model changed");
        Ok(())
    }
}

/// `text` with its top-level `default_model:` line set to `model` (added first when absent).
fn with_default_model(text: &str, model: &str) -> String {
    let line = format!(
        "default_model: {}",
        serde_json::to_string(model).expect("json string")
    );
    let mut found = false;
    let mut out: Vec<String> = text
        .lines()
        .map(|l| {
            if !found
                && l.strip_prefix("default_model")
                    .is_some_and(|r| r.trim_start().starts_with(':'))
            {
                found = true;
                line.clone()
            } else {
                l.to_string()
            }
        })
        .collect();
    if !found {
        out.insert(0, line);
    }
    let mut s = out.join("\n");
    s.push('\n');
    s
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
}
