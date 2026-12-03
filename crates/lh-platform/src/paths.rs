//! Where Little Helper keeps data, config and cache (spec: platform-paths).

use std::path::{Path, PathBuf};

use lh_core::{Error, Result};

/// Resolved Little Helper directories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub data: PathBuf,
    pub config: PathBuf,
    pub cache: PathBuf,
    /// Daemon log files (spec: service-autostart).
    pub logs: PathBuf,
}

/// OS family used for path resolution. Separate from `cfg` so both are testable everywhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Macos,
    Linux,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(target_os = "macos") {
            Os::Macos
        } else {
            Os::Linux
        }
    }
}

/// Inputs for resolution: home directory and the relevant environment variables.
#[derive(Debug, Clone, Default)]
pub struct Env {
    pub home: PathBuf,
    pub lh_home: Option<String>,
    pub xdg_data_home: Option<String>,
    pub xdg_config_home: Option<String>,
    pub xdg_cache_home: Option<String>,
    pub xdg_state_home: Option<String>,
}

impl Env {
    /// Read from the real process environment.
    pub fn from_process() -> Env {
        let home = directories::BaseDirs::new()
            .map(|b| b.home_dir().to_path_buf())
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("/"));
        Env {
            home,
            lh_home: std::env::var("LH_HOME").ok(),
            xdg_data_home: std::env::var("XDG_DATA_HOME").ok(),
            xdg_config_home: std::env::var("XDG_CONFIG_HOME").ok(),
            xdg_cache_home: std::env::var("XDG_CACHE_HOME").ok(),
            xdg_state_home: std::env::var("XDG_STATE_HOME").ok(),
        }
    }
}

fn non_empty(v: &Option<String>) -> Option<PathBuf> {
    v.as_deref().filter(|s| !s.is_empty()).map(PathBuf::from)
}

/// Pure resolution of Little Helper directories for `os` given `env`.
pub fn resolve(os: Os, env: &Env) -> Paths {
    if let Some(root) = non_empty(&env.lh_home) {
        return Paths {
            data: root.join("data"),
            config: root.join("config"),
            cache: root.join("cache"),
            logs: root.join("logs"),
        };
    }
    match os {
        Os::Macos => {
            let support = env.home.join("Library/Application Support/Little Helper");
            Paths {
                data: support.clone(),
                config: support,
                cache: env.home.join("Library/Caches/Little Helper"),
                logs: env.home.join("Library/Logs/Little Helper"),
            }
        }
        Os::Linux => {
            let xdg = |v: &Option<String>, fallback: &str| {
                non_empty(v)
                    .unwrap_or_else(|| env.home.join(fallback))
                    .join("little-helper")
            };
            Paths {
                data: xdg(&env.xdg_data_home, ".local/share"),
                config: xdg(&env.xdg_config_home, ".config"),
                cache: xdg(&env.xdg_cache_home, ".cache"),
                logs: xdg(&env.xdg_state_home, ".local/state"),
            }
        }
    }
}

/// Directories for the current process.
pub fn current() -> Paths {
    resolve(Os::current(), &Env::from_process())
}

/// Where the per-user service definition lives (spec: service-autostart, "OS service
/// mechanisms"): `~/Library/LaunchAgents` on macOS, `$XDG_CONFIG_HOME/systemd/user` (fallback
/// `~/.config/systemd/user`) on Linux. With `LH_HOME` it is `$LH_HOME/service`, so tests and
/// portable installs never touch the user's real service directory.
pub fn service_dir(os: Os, env: &Env) -> PathBuf {
    if let Some(root) = non_empty(&env.lh_home) {
        return root.join("service");
    }
    match os {
        Os::Macos => env.home.join("Library/LaunchAgents"),
        Os::Linux => non_empty(&env.xdg_config_home)
            .unwrap_or_else(|| env.home.join(".config"))
            .join("systemd/user"),
    }
}

/// Pinned copy of `lhd` the service runs (spec: service-autostart, "Pinned service binary"):
/// `<data>/bin/lhd` — `~/Library/Application Support/Little Helper/bin/lhd` on macOS,
/// `$XDG_DATA_HOME/little-helper/bin/lhd` (fallback `~/.local/share/...`) on Linux,
/// `$LH_HOME/data/bin/lhd` with `LH_HOME`. Builds never write there, only `lh service
/// install|update` does.
pub fn service_binary(paths: &Paths) -> PathBuf {
    paths.data.join("bin").join("lhd")
}

/// Home directory of the current user.
pub fn home() -> PathBuf {
    Env::from_process().home
}

/// User-level MCP configuration files of other agents (add-memory-mcp-server; formats checked
/// against each client's docs on 2026-12-01). Same location on macOS and Linux.
pub mod mcp_clients {
    use std::path::{Path, PathBuf};

    /// Claude Code keeps user-scoped MCP servers in `~/.claude.json` (written by
    /// `claude mcp add --scope user`).
    pub fn claude_code(home: &Path) -> PathBuf {
        home.join(".claude.json")
    }

    /// Codex: `[mcp_servers.<name>]` tables in `~/.codex/config.toml`.
    pub fn codex(home: &Path) -> PathBuf {
        home.join(".codex/config.toml")
    }

    /// Cursor: global `mcpServers` in `~/.cursor/mcp.json`.
    pub fn cursor(home: &Path) -> PathBuf {
        home.join(".cursor/mcp.json")
    }
}

/// Skill folders of other agents that `lh skills add claude|codex` imports from (change
/// add-skills-registry). Same location on macOS and Linux.
pub mod skill_sources {
    use std::path::{Path, PathBuf};

    /// Claude Code personal skills: `~/.claude/skills/<name>/SKILL.md`.
    pub fn claude(home: &Path) -> PathBuf {
        home.join(".claude/skills")
    }

    /// Codex personal skills: `~/.codex/skills/<name>/SKILL.md`.
    pub fn codex(home: &Path) -> PathBuf {
        home.join(".codex/skills")
    }

    /// Hermes Agent skills: `~/.hermes/skills/<category>/<name>/SKILL.md`.
    pub fn hermes(home: &Path) -> PathBuf {
        home.join(".hermes/skills")
    }

    /// Installed Little Helper skills: `<data>/skills/<name>/`.
    pub fn installed(paths: &super::Paths) -> PathBuf {
        paths.data.join("skills")
    }
}

/// The Codex program for code tasks (change add-codex-executor): the CLI bundled with the
/// Codex app on macOS, else `codex` in the usual install folders. `None` when none exists.
pub fn codex_binary(home: &Path) -> Option<PathBuf> {
    codex_candidates(Os::current(), home)
        .into_iter()
        .find(|p| p.is_file())
}

/// Codex's own folder (`~/.codex`): its login `auth.json` and `config.toml`. Same on macOS and
/// Linux.
pub fn codex_user_dir(home: &Path) -> PathBuf {
    home.join(".codex")
}

/// Where [`codex_binary`] looks, in order.
pub fn codex_candidates(os: Os, home: &Path) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if os == Os::Macos {
        v.push(PathBuf::from(
            "/Applications/Codex.app/Contents/Resources/codex-cli/bin/codex",
        ));
        v.push(home.join("Applications/Codex.app/Contents/Resources/codex-cli/bin/codex"));
        v.push(PathBuf::from("/opt/homebrew/bin/codex"));
    }
    v.push(home.join(".local/bin/codex"));
    v.push(home.join(".cargo/bin/codex"));
    v.push(PathBuf::from("/usr/local/bin/codex"));
    v.push(PathBuf::from("/usr/bin/codex"));
    v
}

/// Directories holding secrets that tools and sandboxed commands must never read
/// (spec: file-tools "Secret deny-list", platform-sandbox "Sandbox policy"): SSH, GnuPG, cloud
/// and tool credentials, the OS keychain, and Little Helper's own data and config.
pub fn secret_dirs(home: &Path, lh: &Paths) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = [
        ".ssh",
        ".gnupg",
        ".aws",
        ".config/gh",
        ".codex",
        ".lor",
        "Library/Keychains",
    ]
    .iter()
    .map(|d| home.join(d))
    .collect();
    for d in [&lh.data, &lh.config] {
        if !v.contains(d) {
            v.push(d.clone());
        }
    }
    v
}

/// File name patterns (globs) of secret files refused by file tools wherever they are.
pub const SECRET_FILE_NAMES: &[&str] = &[
    ".env",
    ".env.*",
    "*.pem",
    "*.key",
    "id_rsa*",
    "id_ed25519*",
    ".netrc",
    ".npmrc",
    ".pypirc",
    "credentials.json",
];

/// Default root folders for file tools: `~/Documents`, `~/Desktop`, `~/Downloads`,
/// `~/Projects` (callers skip the ones that do not exist).
pub fn default_roots(home: &Path) -> Vec<PathBuf> {
    ["Documents", "Desktop", "Downloads", "Projects"]
        .iter()
        .map(|d| home.join(d))
        .collect()
}

/// Where the desktop app saves exports such as diagrams: `~/Downloads` on both systems
/// (change add-chat-diagrams).
pub fn downloads_dir(home: &Path) -> PathBuf {
    home.join("Downloads")
}

/// Create `dir` (with parents) if missing and check that it is writable.
pub fn ensure_dir(dir: &Path) -> Result<()> {
    let io = |context, source| Error::Io {
        context,
        path: dir.to_path_buf(),
        source,
    };
    std::fs::create_dir_all(dir).map_err(|e| io("cannot create directory", e))?;
    let probe = dir.join(format!(".lh-write-probe-{}", std::process::id()));
    std::fs::write(&probe, b"").map_err(|e| io("directory is not writable", e))?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(home: &str) -> Env {
        Env {
            home: PathBuf::from(home),
            ..Env::default()
        }
    }

    /// service-autostart "Pinned binary location".
    #[test]
    fn pinned_binary_location() {
        assert_eq!(
            service_binary(&resolve(Os::Macos, &env("/Users/u"))),
            PathBuf::from("/Users/u/Library/Application Support/Little Helper/bin/lhd")
        );
        assert_eq!(
            service_binary(&resolve(Os::Linux, &env("/home/u"))),
            PathBuf::from("/home/u/.local/share/little-helper/bin/lhd")
        );
        let mut e = env("/home/u");
        e.xdg_data_home = Some("/xdg".into());
        assert_eq!(
            service_binary(&resolve(Os::Linux, &e)),
            PathBuf::from("/xdg/little-helper/bin/lhd")
        );
        e.lh_home = Some("/tmp/h1".into());
        for os in [Os::Macos, Os::Linux] {
            assert_eq!(
                service_binary(&resolve(os, &e)),
                PathBuf::from("/tmp/h1/data/bin/lhd")
            );
        }
    }

    #[test]
    fn macos_defaults() {
        let p = resolve(Os::Macos, &env("/Users/u"));
        assert_eq!(
            p.data,
            PathBuf::from("/Users/u/Library/Application Support/Little Helper")
        );
        assert_eq!(
            p.config,
            PathBuf::from("/Users/u/Library/Application Support/Little Helper")
        );
        assert_eq!(
            p.cache,
            PathBuf::from("/Users/u/Library/Caches/Little Helper")
        );
        assert_eq!(p.logs, PathBuf::from("/Users/u/Library/Logs/Little Helper"));
    }

    #[test]
    fn logs_dir_per_os() {
        let mut e = env("/home/u");
        assert_eq!(
            resolve(Os::Linux, &e).logs,
            PathBuf::from("/home/u/.local/state/little-helper")
        );
        e.xdg_state_home = Some("/tmp/state".into());
        assert_eq!(
            resolve(Os::Linux, &e).logs,
            PathBuf::from("/tmp/state/little-helper")
        );
        e.lh_home = Some("/tmp/h1".into());
        assert_eq!(resolve(Os::Linux, &e).logs, PathBuf::from("/tmp/h1/logs"));
        assert_eq!(resolve(Os::Macos, &e).logs, PathBuf::from("/tmp/h1/logs"));
    }

    #[test]
    fn service_dir_per_os() {
        let mut e = env("/home/u");
        assert_eq!(
            service_dir(Os::Macos, &e),
            PathBuf::from("/home/u/Library/LaunchAgents")
        );
        assert_eq!(
            service_dir(Os::Linux, &e),
            PathBuf::from("/home/u/.config/systemd/user")
        );
        e.xdg_config_home = Some("/tmp/cfg".into());
        assert_eq!(
            service_dir(Os::Linux, &e),
            PathBuf::from("/tmp/cfg/systemd/user")
        );
        e.lh_home = Some("/tmp/h1".into());
        assert_eq!(service_dir(Os::Macos, &e), PathBuf::from("/tmp/h1/service"));
    }

    #[test]
    fn linux_xdg_defaults_and_fallbacks() {
        let mut e = env("/home/u");
        e.xdg_data_home = Some("/tmp/xdg-data".into());
        let p = resolve(Os::Linux, &e);
        assert_eq!(p.data, PathBuf::from("/tmp/xdg-data/little-helper"));
        assert_eq!(p.config, PathBuf::from("/home/u/.config/little-helper"));
        assert_eq!(p.cache, PathBuf::from("/home/u/.cache/little-helper"));
    }

    #[test]
    fn lh_home_overrides_every_os() {
        for os in [Os::Macos, Os::Linux] {
            let mut e = env("/home/u");
            e.lh_home = Some("/tmp/h1".into());
            e.xdg_data_home = Some("/ignored".into());
            let p = resolve(os, &e);
            assert_eq!(p.data, PathBuf::from("/tmp/h1/data"));
            assert_eq!(p.config, PathBuf::from("/tmp/h1/config"));
            assert_eq!(p.cache, PathBuf::from("/tmp/h1/cache"));
        }
    }

    #[test]
    fn empty_override_is_ignored() {
        let mut e = env("/home/u");
        e.lh_home = Some(String::new());
        e.xdg_data_home = Some(String::new());
        let p = resolve(Os::Linux, &e);
        assert_eq!(p.data, PathBuf::from("/home/u/.local/share/little-helper"));
    }

    #[test]
    fn ensure_dir_creates_missing() {
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("a/b/c");
        ensure_dir(&d).unwrap();
        assert!(d.is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn unwritable_dir_error_contains_path() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let d = t.path().join("ro");
        std::fs::create_dir(&d).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o555)).unwrap();
        // root ignores permissions (some CI containers); skip in that case
        if std::fs::write(d.join("x"), b"").is_ok() {
            return;
        }
        let err = ensure_dir(&d).unwrap_err().to_string();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(err.contains(d.to_str().unwrap()), "{err}");
    }
}
