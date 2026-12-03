//! `shell_run`: a command line in the OS sandbox, only with approval; `shell_read`: a
//! read-only command (no writes but its temp dir, no network, reads only inside the allowed
//! roots) that runs without approval (spec: shell-tool).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use lh_platform::sandbox::{self, Mechanism, Policy};
use lh_proto::Risk;
use serde_json::{Value, json};

use super::{Tool, ToolCtx, ToolEnv};

pub const DEFAULT_TIMEOUT_S: u64 = 120;
pub const MAX_TIMEOUT_S: u64 = 600;
/// Bytes kept per output stream (beginning and end).
pub const MAX_STREAM: usize = 16 * 1024;

pub struct ShellRun {
    env: Arc<ToolEnv>,
}

/// A checked call.
struct Prepared {
    mechanism: Mechanism,
    command: String,
    workdir: PathBuf,
    network: bool,
    timeout_s: u64,
}

impl ShellRun {
    pub fn new(env: Arc<ToolEnv>) -> ShellRun {
        ShellRun { env }
    }

    fn check(&self, args: &Value) -> Result<Prepared, String> {
        // No sandbox, no shell: refuse before looking at anything else.
        let mechanism = self.env.sandbox.clone().map_err(|e| {
            format!("shell_run is unavailable because no OS sandbox can be used: {e}")
        })?;
        let command = args
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if command.trim().is_empty() {
            return Err("command is empty".into());
        }
        let wd = args.get("workdir").and_then(Value::as_str).unwrap_or("");
        let workdir = resolve_workdir(&self.env, wd)?;
        let timeout_s = args
            .get("timeout_s")
            .and_then(Value::as_u64)
            .unwrap_or(DEFAULT_TIMEOUT_S)
            .clamp(1, MAX_TIMEOUT_S);
        Ok(Prepared {
            mechanism,
            command,
            network: project_policy(&workdir, &self.env)
                .shell_run_network(self.env.settings.current().tools.shell.network),
            workdir,
            timeout_s,
        })
    }
}

/// The working folder argument resolved inside the allowed roots; it must be a folder.
fn resolve_workdir(env: &ToolEnv, wd: &str) -> Result<PathBuf, String> {
    let workdir = env.policy().resolve(wd)?;
    if !workdir.is_dir() {
        return Err(format!(
            "working folder {} is not an existing folder",
            workdir.display()
        ));
    }
    Ok(workdir)
}

/// Folders inside the denied data folder that commands may read and run (never write): the
/// installed skills, so a skill's `scripts/` work from where `skill_read` shows them
/// (change fix-known-issues-2026-12). Empty when no skill is installed.
fn read_exceptions(env: &ToolEnv) -> Vec<PathBuf> {
    let skills = lh_platform::paths::skill_sources::installed(&env.paths);
    if skills.is_dir() {
        vec![skills]
    } else {
        Vec::new()
    }
}

fn secret_names() -> Vec<String> {
    lh_platform::paths::SECRET_FILE_NAMES
        .iter()
        .map(|s| s.to_string())
        .collect()
}

/// `exit code`, `timed out`, stdout and stderr as the model receives them.
fn report(o: &sandbox::Output, timeout_s: u64) -> String {
    let code = match (o.exit_code, o.signal) {
        (Some(c), _) => c.to_string(),
        (None, Some(s)) => format!("none (killed by signal {s})"),
        (None, None) => "none".into(),
    };
    let timed_out = if o.timed_out {
        format!("true (killed with its process group after {timeout_s} s)")
    } else {
        "false".into()
    };
    format!(
        "exit code: {code}\ntimed out: {timed_out}\n--- stdout ---\n{}\n--- stderr ---\n{}",
        o.stdout.trim_end(),
        o.stderr.trim_end()
    )
}

/// The policy of the workspace project containing `workdir` (the nearest `.lh/project.yaml`
/// inside the allowed roots). An unreadable or invalid manifest fails closed: `shell_read`
/// asks and `shell_run` gets no network.
pub fn project_policy(workdir: &Path, env: &ToolEnv) -> lh_projects::manifest::Policy {
    let roots = env.policy().roots().to_vec();
    let Some(stop) = roots.iter().find(|r| workdir.starts_with(r)) else {
        return Default::default();
    };
    match lh_projects::manifest::Manifest::find_up(workdir, stop) {
        None => Default::default(),
        Some(Ok(m)) => m.policy,
        Some(Err(e)) => {
            tracing::warn!(error = %e, "invalid project manifest; shell policies fail closed");
            lh_projects::manifest::Policy {
                shell_read: "ask".into(),
                shell_run_network: Some(false),
                ..Default::default()
            }
        }
    }
}

fn describe(p: &Prepared) -> String {
    format!(
        "command: {}\nworkdir: {}\nnetwork: {}\ntimeout: {} s\nsandbox: {}",
        p.command,
        p.workdir.display(),
        if p.network {
            "allowed (tools.shell.network: true)"
        } else {
            "denied"
        },
        p.timeout_s,
        p.mechanism.name()
    )
}

impl Tool for ShellRun {
    fn name(&self) -> &str {
        "shell_run"
    }

    fn description(&self) -> &str {
        "Run a command line with /bin/sh -c in an OS sandbox, after the user approves it. Only for commands that change files or need the network: to look into files and documents use shell_read, which needs no approval. Writes are allowed only in the working folder (inside the allowed roots) and $TMPDIR; secret folders are unreadable (installed skills stay readable and runnable, read-only); network is off unless the user enabled it. Returns exit code, timeout flag, stdout and stderr (16 KiB each, beginning and end kept)."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "command": {"type": "string", "description": "Shell command line."},
                "workdir": {"type": "string", "description": "Working folder (default: the first allowed root)."},
                "timeout_s": {"type": "integer", "minimum": 1, "maximum": MAX_TIMEOUT_S, "description": "Kill after this many seconds (default 120)."}
            },
            "required": ["command"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::External
    }

    /// Command output can carry file or web content.
    fn untrusted_output(&self) -> bool {
        true
    }

    fn prepare(&self, args: &Value) -> Result<Option<String>, String> {
        self.check(args).map(|p| Some(describe(&p)))
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let p = self.check(&args)?;
            let mut policy = Policy::new(&p.workdir);
            policy.deny_read = lh_platform::paths::secret_dirs(&self.env.home, &self.env.paths);
            policy.deny_names = secret_names();
            policy.read_exceptions = read_exceptions(&self.env);
            policy.network = p.network;
            policy.env = sandbox::scrub_env(self.env.env.iter().cloned());
            policy.timeout = Duration::from_secs(p.timeout_s);
            policy.max_output = MAX_STREAM;
            let o = sandbox::run(&p.mechanism, &policy, &p.command)
                .await
                .map_err(|e| format!("cannot start the sandboxed command: {e}"))?;
            Ok(report(&o, p.timeout_s))
        })
    }
}

/// Wall-clock and CPU limit of `shell_read`, seconds.
pub const READ_TIMEOUT_S: u64 = 20;
/// Largest file `shell_read` may write into its temp dir (e.g. an unpacked archive member).
pub const READ_MAX_FILE: u64 = 64 * 1024 * 1024;
/// Document helpers mentioned to the model when present.
pub const READ_HELPERS: &[&str] = &["textutil", "unzip", "pdftotext", "python3"];
/// Folders added to `PATH` of `shell_read` (the daemon may run with launchd's minimal `PATH`).
const READ_PATH: &[&str] = &[
    "/usr/bin",
    "/bin",
    "/usr/sbin",
    "/sbin",
    "/usr/local/bin",
    "/opt/homebrew/bin",
];

/// `shell_read`: a read-only command (spec: shell-tool, "Read-only commands"). It can read
/// only the system folders and the allowed roots (minus secrets), write only its per-call temp
/// dir, has no network and runs at most [`READ_TIMEOUT_S`] seconds, so it cannot change
/// anything or send data out and needs no approval, even after untrusted content.
pub struct ShellRead {
    env: Arc<ToolEnv>,
    description: String,
}

impl ShellRead {
    pub fn new(env: Arc<ToolEnv>) -> ShellRead {
        let path = read_path(&env.env);
        let found: Vec<&str> = READ_HELPERS
            .iter()
            .copied()
            .filter(|h| {
                std::env::split_paths(&path).any(|d| {
                    let p = d.join(h);
                    p.is_file()
                })
            })
            .collect();
        let helpers = if found.is_empty() {
            "none of textutil, unzip, pdftotext".to_string()
        } else {
            found.join(", ")
        };
        let description = format!(
            "Run a read-only inspection command line with /bin/sh -c in an OS sandbox, without asking the user. Use it to look into files and documents: list, search, count, convert to text (e.g. `unzip -p book.xlsx xl/sharedStrings.xml`, `unzip -p book.xlsx xl/worksheets/sheet1.xml`, `textutil -convert txt -stdout file.docx`, `pdftotext file.pdf -`). Helpers found on this machine: {helpers}. The command can read only inside the allowed folders and the installed skills (secrets are unreadable), cannot write anywhere except $TMPDIR (a fresh empty folder), has no network and is stopped after {READ_TIMEOUT_S} s. Anything that changes files or needs the network goes to shell_run, which asks the user. Returns exit code, stdout and stderr (16 KiB each)."
        );
        ShellRead { env, description }
    }

    fn check(&self, args: &Value) -> Result<(Mechanism, String, PathBuf), String> {
        let mechanism = self.env.sandbox.clone().map_err(|e| {
            format!("shell_read is unavailable because no OS sandbox can be used: {e}")
        })?;
        let command = args
            .get("command")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if command.trim().is_empty() {
            return Err("command is empty".into());
        }
        let wd = args.get("workdir").and_then(Value::as_str).unwrap_or("");
        let workdir = resolve_workdir(&self.env, wd)?;
        Ok((mechanism, command, workdir))
    }
}

/// `PATH` of `shell_read`: the daemon's `PATH` plus [`READ_PATH`], without duplicates.
fn read_path(env: &[(std::ffi::OsString, std::ffi::OsString)]) -> std::ffi::OsString {
    let mut dirs: Vec<PathBuf> = env
        .iter()
        .find(|(k, _)| k == "PATH")
        .map(|(_, v)| std::env::split_paths(v).collect())
        .unwrap_or_default();
    for d in READ_PATH {
        let d = PathBuf::from(d);
        if !dirs.contains(&d) {
            dirs.push(d);
        }
    }
    std::env::join_paths(dirs).unwrap_or_default()
}

impl Tool for ShellRead {
    fn name(&self) -> &str {
        "shell_read"
    }

    fn description(&self) -> &str {
        &self.description
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "command": {"type": "string", "description": "Shell command line that only reads."},
                "workdir": {"type": "string", "description": "Working folder, read-only (default: the first allowed root)."}
            },
            "required": ["command"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    /// Command output carries file content.
    fn untrusted_output(&self) -> bool {
        true
    }

    fn prepare(&self, args: &Value) -> Result<Option<String>, String> {
        let (m, command, workdir) = self.check(args)?;
        Ok(Some(format!(
            "command: {command}\nworkdir: {} (read-only)\nnetwork: denied\ntimeout: {READ_TIMEOUT_S} s\nsandbox: {}",
            workdir.display(),
            m.name()
        )))
    }

    /// `policy.shell_read: ask` in the project of the working folder.
    fn asks_in(&self, args: &Value, ctx: &ToolCtx) -> Option<String> {
        let (_, _, workdir) = self.check(args).ok()?;
        project_policy(&workdir, &self.env)
            .shell_read_asks()
            .then(|| lh_core::i18n::t(ctx.lang, "approval.reason.project_shell_read").to_string())
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let (m, command, workdir) = self.check(&args)?;
            let mut policy = Policy::new(&workdir);
            policy.workdir_read_only = true;
            policy.readable = Some(self.env.policy().roots().to_vec());
            policy.deny_read = lh_platform::paths::secret_dirs(&self.env.home, &self.env.paths);
            policy.deny_names = secret_names();
            policy.read_exceptions = read_exceptions(&self.env);
            policy.network = false;
            let mut env = sandbox::scrub_env(self.env.env.iter().cloned());
            env.retain(|(k, _)| k != "PATH");
            env.push(("PATH".into(), read_path(&self.env.env)));
            policy.env = env;
            policy.timeout = Duration::from_secs(READ_TIMEOUT_S);
            policy.cpu_seconds = Some(READ_TIMEOUT_S);
            policy.max_file_bytes = Some(READ_MAX_FILE);
            policy.max_output = MAX_STREAM;
            let o = sandbox::run(&m, &policy, &command)
                .await
                .map_err(|e| format!("cannot start the sandboxed command: {e}"))?;
            Ok(report(&o, READ_TIMEOUT_S))
        })
    }
}
