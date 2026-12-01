//! `shell_run`: a command line in the OS sandbox, only with approval (spec: shell-tool).

use std::path::PathBuf;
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
        let workdir = self.env.policy().resolve(wd)?;
        if !workdir.is_dir() {
            return Err(format!(
                "working folder {} is not an existing folder",
                workdir.display()
            ));
        }
        let timeout_s = args
            .get("timeout_s")
            .and_then(Value::as_u64)
            .unwrap_or(DEFAULT_TIMEOUT_S)
            .clamp(1, MAX_TIMEOUT_S);
        Ok(Prepared {
            mechanism,
            command,
            workdir,
            network: self.env.settings.current().tools.shell.network,
            timeout_s,
        })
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
        "Run a command line with /bin/sh -c in an OS sandbox, after the user approves it. Writes are allowed only in the working folder (inside the allowed roots) and $TMPDIR; secret folders are unreadable; network is off unless the user enabled it. Returns exit code, timeout flag, stdout and stderr (16 KiB each, beginning and end kept)."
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
            policy.network = p.network;
            policy.env = sandbox::scrub_env(self.env.env.iter().cloned());
            policy.timeout = Duration::from_secs(p.timeout_s);
            policy.max_output = MAX_STREAM;
            let o = sandbox::run(&p.mechanism, &policy, &p.command)
                .await
                .map_err(|e| format!("cannot start the sandboxed command: {e}"))?;
            let code = match (o.exit_code, o.signal) {
                (Some(c), _) => c.to_string(),
                (None, Some(s)) => format!("none (killed by signal {s})"),
                (None, None) => "none".into(),
            };
            let timed_out = if o.timed_out {
                format!(
                    "true (killed with its process group after {} s)",
                    p.timeout_s
                )
            } else {
                "false".into()
            };
            Ok(format!(
                "exit code: {code}\ntimed out: {timed_out}\n--- stdout ---\n{}\n--- stderr ---\n{}",
                o.stdout.trim_end(),
                o.stderr.trim_end()
            ))
        })
    }
}
