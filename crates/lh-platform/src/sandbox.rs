//! Running a child process under OS restrictions (spec: platform-sandbox; design §6–§9).
//!
//! macOS: a Seatbelt profile generated per call and applied with `sandbox-exec`. Linux:
//! `bwrap` (bubblewrap) with a read-only view of `/`, writable binds for the working folder and
//! a per-call temp dir, masked secret directories and `--unshare-net` when network is denied.
//! There is no unsandboxed fallback: when the mechanism is missing, [`probe`] says what to
//! install and callers refuse to run commands.
//!
//! Profile and argument generation are pure functions of a [`Policy`], so both OS paths are
//! unit-tested on either OS; [`run`] executes on the host OS.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};

use crate::paths::Os;

/// The OS sandbox mechanism found on this machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mechanism {
    /// macOS Seatbelt via `sandbox-exec`.
    Seatbelt { exe: PathBuf },
    /// Linux bubblewrap.
    Bubblewrap { exe: PathBuf },
}

impl Mechanism {
    /// Human name for messages and `lh doctor`.
    pub fn name(&self) -> String {
        match self {
            Mechanism::Seatbelt { exe } => format!("Seatbelt ({})", exe.display()),
            Mechanism::Bubblewrap { exe } => format!("bubblewrap ({})", exe.display()),
        }
    }
}

/// No usable sandbox; `message` says what to install or fix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unavailable {
    pub message: String,
}

impl std::fmt::Display for Unavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Unavailable {}

/// What a sandboxed command may do.
#[derive(Debug, Clone)]
pub struct Policy {
    /// Working folder (writable). Must exist.
    pub workdir: PathBuf,
    /// Additional writable paths.
    pub writable: Vec<PathBuf>,
    /// Paths that must not be readable (secret directories or files).
    pub deny_read: Vec<PathBuf>,
    /// Allow network access.
    pub network: bool,
    /// The complete environment of the command (see [`scrub_env`]).
    pub env: Vec<(OsString, OsString)>,
    /// Kill the command (with its process group) after this long.
    pub timeout: Duration,
    /// Bytes kept per output stream (half from the beginning, half from the end).
    pub max_output: usize,
    /// The working folder is only readable (read-only mode: only the per-call temp dir and
    /// [`Policy::writable`] can be written).
    pub workdir_read_only: bool,
    /// `None`: the whole filesystem is readable (minus [`Policy::deny_read`]). `Some(paths)`:
    /// only the OS system folders ([`system_read_paths`]), the working folder, the temp dir and
    /// these paths are readable; elsewhere only metadata (stat) works.
    pub readable: Option<Vec<PathBuf>>,
    /// CPU seconds limit (`ulimit -t`), when set.
    pub cpu_seconds: Option<u64>,
    /// Largest file the command may write, in bytes (`ulimit -f`), when set.
    pub max_file_bytes: Option<u64>,
    /// Secret file names (`*` wildcards, e.g. `.env`, `*.pem`) that must not be readable
    /// anywhere. Seatbelt matches them by regex; bwrap masks the matching files found under the
    /// working folder, the [`Policy::readable`] paths, the writable paths and the
    /// [`Policy::read_exceptions`] (see [`name_scan_dirs`]; at most [`NAME_SCAN_LIMIT`] entries
    /// in total, the working folder first).
    pub deny_names: Vec<String>,
    /// Folders inside [`Policy::deny_read`] that stay readable (and executable) but never
    /// writable, e.g. the installed skills under the Little Helper data folder. Secret file
    /// names inside them stay unreadable.
    pub read_exceptions: Vec<PathBuf>,
}

/// Directory entries scanned for [`Policy::deny_names`] on Linux, over all scanned folders.
pub const NAME_SCAN_LIMIT: usize = 50_000;

impl Policy {
    /// Defaults: no extra writable paths, no network, 120 s, 16 KiB per stream.
    pub fn new(workdir: impl Into<PathBuf>) -> Policy {
        Policy {
            workdir: workdir.into(),
            writable: Vec::new(),
            deny_read: Vec::new(),
            network: false,
            env: Vec::new(),
            timeout: Duration::from_secs(120),
            max_output: 16 * 1024,
            workdir_read_only: false,
            readable: None,
            cpu_seconds: None,
            max_file_bytes: None,
            deny_names: Vec::new(),
            read_exceptions: Vec::new(),
        }
    }

    /// The writable paths: the working folder (unless read-only), `tmp` and the extras.
    fn writable_paths(&self, tmp: &Path) -> Vec<PathBuf> {
        let mut w = Vec::new();
        if !self.workdir_read_only {
            w.push(real(&self.workdir));
        }
        w.push(real(tmp));
        w.extend(self.writable.iter().map(|p| real(p)));
        w
    }
}

/// OS folders a read-limited command may read so that programs start (binaries, libraries,
/// system configuration, time zones, `/dev`). Never a home folder.
pub fn system_read_paths(os: Os) -> &'static [&'static str] {
    match os {
        Os::Macos => &[
            "/usr",
            "/bin",
            "/sbin",
            "/System",
            "/Library",
            "/private/etc",
            "/private/var/select",
            "/private/var/db/timezone",
            "/opt",
            "/dev",
        ],
        Os::Linux => &[
            "/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/libx32", "/etc", "/opt",
        ],
    }
}

/// Result of a sandboxed command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// Exit code; `None` when killed by a signal.
    pub exit_code: Option<i32>,
    /// Signal that ended the command, if any.
    pub signal: Option<i32>,
    pub timed_out: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Whether an environment variable name looks like a secret: `*_API_KEY`, `*_TOKEN`, `*_KEY`,
/// `*SECRET*`, `*PASSWORD*`, `*CREDENTIAL*`, or an agent socket (`SSH_AUTH_SOCK`).
pub fn is_secret_env(name: &str) -> bool {
    let n = name.to_ascii_uppercase();
    n.ends_with("_TOKEN")
        || n.ends_with("_KEY")
        || n.contains("API_KEY")
        || n.contains("SECRET")
        || n.contains("PASSWORD")
        || n.contains("PASSWD")
        || n.contains("CREDENTIAL")
        || n == "TOKEN"
        || n == "SSH_AUTH_SOCK"
        || n == "GPG_AGENT_INFO"
}

/// The environment without secret variables (see [`is_secret_env`]).
pub fn scrub_env(
    vars: impl IntoIterator<Item = (OsString, OsString)>,
) -> Vec<(OsString, OsString)> {
    vars.into_iter()
        .filter(|(k, _)| !is_secret_env(&k.to_string_lossy()))
        .collect()
}

/// Find the sandbox mechanism of the current OS and check that it works.
pub fn probe() -> Result<Mechanism, Unavailable> {
    probe_with(Os::current(), &find_executable, &self_test)
}

/// [`probe`] with injected lookup and self-test (tests simulate a missing `bwrap`).
pub fn probe_with(
    os: Os,
    find: &dyn Fn(&str) -> Option<PathBuf>,
    works: &dyn Fn(&Mechanism) -> Result<(), String>,
) -> Result<Mechanism, Unavailable> {
    let m = match os {
        Os::Macos => match find("sandbox-exec") {
            Some(exe) => Mechanism::Seatbelt { exe },
            None => {
                return Err(Unavailable {
                    message: "sandbox-exec not found (expected /usr/bin/sandbox-exec, part of \
                              macOS); commands cannot be sandboxed, so shell_run is disabled"
                        .into(),
                });
            }
        },
        Os::Linux => match find("bwrap") {
            Some(exe) => Mechanism::Bubblewrap { exe },
            None => {
                return Err(Unavailable {
                    message: "bubblewrap (bwrap) not found; install it, e.g. `sudo apt install \
                              bubblewrap` or `sudo dnf install bubblewrap`; until then shell_run \
                              is disabled"
                        .into(),
                });
            }
        },
    };
    works(&m).map_err(|e| Unavailable {
        message: match &m {
            Mechanism::Bubblewrap { .. } => format!(
                "bwrap is installed but cannot create a sandbox ({e}); unprivileged user \
                 namespaces may be disabled (e.g. AppArmor `kernel.apparmor_restrict_unprivileged_userns`); \
                 shell_run is disabled"
            ),
            Mechanism::Seatbelt { .. } => {
                format!("sandbox-exec does not work ({e}); shell_run is disabled")
            }
        },
    })?;
    Ok(m)
}

/// Find an executable: `/usr/bin/<name>` first (sandbox-exec lives there), then `PATH`.
pub fn find_executable(name: &str) -> Option<PathBuf> {
    let fixed = Path::new("/usr/bin").join(name);
    if is_executable(&fixed) {
        return Some(fixed);
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(name))
        .find(|p| is_executable(p))
}

fn is_executable(p: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        p.metadata()
            .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        p.is_file()
    }
}

/// Run a trivial command in a minimal sandbox to see that the mechanism works here.
fn self_test(m: &Mechanism) -> Result<(), String> {
    let mut cmd = match m {
        Mechanism::Seatbelt { exe } => {
            let mut c = std::process::Command::new(exe);
            c.args(["-p", "(version 1)(allow default)", "/usr/bin/true"]);
            c
        }
        Mechanism::Bubblewrap { exe } => {
            let mut c = std::process::Command::new(exe);
            c.args([
                "--ro-bind",
                "/",
                "/",
                "--dev",
                "/dev",
                "--unshare-pid",
                "--unshare-net",
                "--die-with-parent",
                "--",
                "/bin/sh",
                "-c",
                "true",
            ]);
            c
        }
    };
    let out = cmd
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if err.is_empty() {
            format!("exit status {}", out.status)
        } else {
            err
        })
    }
}

/// Canonical form when the path exists (Seatbelt matches real paths, e.g. `/private/tmp`).
fn real(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// A string literal in Seatbelt profile syntax.
fn sb_str(p: &Path) -> String {
    let s = p.to_string_lossy();
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        if c == '"' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// A Seatbelt regex matching an absolute path whose last component matches `name` (`*` only).
fn name_regex(name: &str) -> String {
    let mut r = String::from("/");
    for c in name.chars() {
        match c {
            '*' => r.push_str("[^/]*"),
            c if c.is_ascii_alphanumeric() || c == '_' || c == '-' => r.push(c),
            '"' => r.push('.'),
            c => {
                r.push('\\');
                r.push(c);
            }
        }
    }
    r.push('$');
    r
}

/// Whether file name `n` matches `pattern` with `*` wildcards.
pub fn name_matches(pattern: &str, n: &str) -> bool {
    fn go(p: &[u8], n: &[u8]) -> bool {
        match p.split_first() {
            None => n.is_empty(),
            Some((b'*', rest)) => (0..=n.len()).any(|i| go(rest, &n[i..])),
            Some((c, rest)) => n.first() == Some(c) && go(rest, &n[1..]),
        }
    }
    go(pattern.as_bytes(), n.as_bytes())
}

/// Folders bwrap scans for [`Policy::deny_names`], in order: the working folder, then the
/// [`Policy::readable`] paths, the writable paths and the [`Policy::read_exceptions`] (real
/// paths; a folder inside an earlier one is dropped). The per-call temp dir starts empty.
pub fn name_scan_dirs(policy: &Policy) -> Vec<PathBuf> {
    let mut candidates = vec![real(&policy.workdir)];
    if let Some(r) = &policy.readable {
        candidates.extend(r.iter().map(|p| real(p)));
    }
    candidates.extend(policy.writable.iter().map(|p| real(p)));
    candidates.extend(policy.read_exceptions.iter().map(|p| real(p)));
    let mut out: Vec<PathBuf> = Vec::new();
    for c in candidates {
        if !out.iter().any(|o| c.starts_with(o)) {
            out.push(c);
        }
    }
    out
}

/// Files under `dirs` whose names match one of `names` (not following symlinks), scanning at
/// most `limit` entries over all folders; a folder already scanned as an earlier entry of
/// `dirs` is not entered again. The flag is `true` when the limit cut the scan short.
fn files_named(dirs: &[PathBuf], names: &[String], limit: usize) -> (Vec<PathBuf>, bool) {
    let mut out = Vec::new();
    let mut seen = 0usize;
    for (i, dir) in dirs.iter().enumerate() {
        let done = &dirs[..i];
        let mut stack = vec![dir.clone()];
        while let Some(d) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else {
                continue;
            };
            for e in rd.flatten() {
                seen += 1;
                if seen > limit {
                    return (out, true);
                }
                let Ok(ft) = e.file_type() else { continue };
                let name = e.file_name();
                let name = name.to_string_lossy();
                if ft.is_dir() {
                    let p = e.path();
                    if !done.contains(&p) {
                        stack.push(p);
                    }
                } else if names.iter().any(|p| name_matches(p, &name)) {
                    out.push(e.path());
                }
            }
        }
    }
    (out, false)
}

/// The Seatbelt profile for `policy` with per-call temp dir `tmp` (design §6). Deny by default;
/// processes, reading everything except the secret paths, writing only in the working folder,
/// `tmp`, the extra writable paths and `/dev/null`; network only when allowed.
pub fn seatbelt_profile(policy: &Policy, tmp: &Path) -> String {
    let writable = policy.writable_paths(tmp);
    let mut p = String::from(
        "(version 1)\n\
         (deny default)\n\
         (allow process*)\n\
         (allow signal (target same-sandbox))\n\
         (allow sysctl-read)\n",
    );
    match &policy.readable {
        None => p.push_str("(allow file-read*)\n"),
        Some(extra) => {
            // Metadata everywhere (path lookups, `stat`); contents only in the listed places.
            p.push_str("(allow file-read-metadata)\n(allow file-read* (literal \"/\")");
            let mut read: Vec<PathBuf> = system_read_paths(Os::Macos)
                .iter()
                .map(PathBuf::from)
                .collect();
            read.push(real(&policy.workdir));
            read.push(real(tmp));
            read.extend(extra.iter().map(|x| real(x)));
            read.extend(policy.writable.iter().map(|x| real(x)));
            for r in &read {
                p.push_str(&format!(" (subpath {})", sb_str(r)));
            }
            p.push_str(")\n");
        }
    }
    p.push_str(
        "(allow file-ioctl (literal \"/dev/null\") (literal \"/dev/tty\"))\n\
         (allow pseudo-tty)\n\
         (allow mach-lookup (global-name \"com.apple.bsd.dirhelper\") \
         (global-name \"com.apple.system.opendirectoryd.libinfo\"))\n",
    );
    p.push_str("(allow file-write* (literal \"/dev/null\") (literal \"/dev/tty\")");
    for w in &writable {
        p.push_str(&format!(" (subpath {})", sb_str(w)));
    }
    p.push_str(")\n");
    if policy.network {
        p.push_str(
            "(allow network*)\n\
             (allow system-socket)\n\
             (allow mach-lookup (global-name \"com.apple.dnssd.service\") \
             (global-name \"com.apple.trustd.agent\") \
             (global-name \"com.apple.SystemConfiguration.configd\"))\n",
        );
    }
    // Last matching rule wins: secret paths stay unreadable and unwritable even inside a
    // writable folder.
    let mut denied: Vec<PathBuf> = Vec::new();
    for d in &policy.deny_read {
        for v in [d.clone(), real(d)] {
            if !denied.contains(&v) {
                denied.push(v);
            }
        }
    }
    if !denied.is_empty() {
        let list: String = denied
            .iter()
            .map(|d| format!(" (subpath {})", sb_str(d)))
            .collect();
        p.push_str(&format!(
            "(deny file-read*{list})\n(deny file-write*{list})\n"
        ));
    }
    // Read-only exceptions inside denied folders (installed skills), then the secret names,
    // which win over everything before them.
    let mut exceptions: Vec<PathBuf> = Vec::new();
    for e in &policy.read_exceptions {
        for v in [e.clone(), real(e)] {
            if !exceptions.contains(&v) {
                exceptions.push(v);
            }
        }
    }
    if !exceptions.is_empty() {
        let list: String = exceptions
            .iter()
            .map(|d| format!(" (subpath {})", sb_str(d)))
            .collect();
        p.push_str(&format!("(allow file-read*{list})\n"));
    }
    if !policy.deny_names.is_empty() {
        let list: String = policy
            .deny_names
            .iter()
            .map(|n| format!(" (regex #\"{}\")", name_regex(n)))
            .collect();
        p.push_str(&format!(
            "(deny file-read*{list})\n(deny file-write*{list})\n"
        ));
    }
    p
}

/// `bwrap` arguments (before `--` and the command) for `policy` with per-call temp dir `tmp`
/// (design §7). Secret paths that exist are masked: directories with an empty tmpfs, files
/// with `/dev/null`.
pub fn bwrap_args(policy: &Policy, tmp: &Path) -> Vec<OsString> {
    let mut a: Vec<OsString> = Vec::new();
    let mut push = |items: &[&std::ffi::OsStr]| a.extend(items.iter().map(|s| s.to_os_string()));
    match &policy.readable {
        None => push(&["--ro-bind".as_ref(), "/".as_ref(), "/".as_ref()]),
        Some(_) => {
            // An empty root with only the system folders and the listed paths (read-only);
            // merged-/usr symlinks such as `/bin -> usr/bin` stay symlinks.
            for s in system_read_paths(Os::Linux) {
                let path = Path::new(s);
                match std::fs::read_link(path) {
                    Ok(target) => push(&["--symlink".as_ref(), target.as_os_str(), path.as_ref()]),
                    Err(_) if path.is_dir() => {
                        push(&["--ro-bind".as_ref(), path.as_ref(), path.as_ref()])
                    }
                    Err(_) => {}
                }
            }
        }
    }
    push(&[
        "--dev".as_ref(),
        "/dev".as_ref(),
        "--proc".as_ref(),
        "/proc".as_ref(),
        "--tmpfs".as_ref(),
        "/tmp".as_ref(),
    ]);
    // Read-only places come after the `/tmp` tmpfs so that folders under `/tmp` stay visible.
    let mut read = Vec::new();
    if policy.workdir_read_only {
        read.push(real(&policy.workdir));
    }
    if let Some(extra) = &policy.readable {
        read.extend(extra.iter().map(|x| real(x)));
    }
    for r in &read {
        push(&["--ro-bind-try".as_ref(), r.as_os_str(), r.as_os_str()]);
    }
    let writable = policy.writable_paths(tmp);
    for w in &writable {
        push(&["--bind".as_ref(), w.as_os_str(), w.as_os_str()]);
    }
    for d in &policy.deny_read {
        let d = real(d);
        if d.is_dir() {
            push(&["--tmpfs".as_ref(), d.as_os_str()]);
        } else if d.exists() {
            push(&["--ro-bind".as_ref(), "/dev/null".as_ref(), d.as_os_str()]);
        }
    }
    // Exceptions are bound read-only over the masked folders (later mounts win).
    for e in &policy.read_exceptions {
        let e = real(e);
        if e.is_dir() {
            push(&["--ro-bind".as_ref(), e.as_os_str(), e.as_os_str()]);
        }
    }
    if !policy.deny_names.is_empty() {
        let (files, cut) =
            files_named(&name_scan_dirs(policy), &policy.deny_names, NAME_SCAN_LIMIT);
        if cut {
            tracing::warn!(
                limit = NAME_SCAN_LIMIT,
                "sandbox: secret file name scan stopped at the entry limit; files named like secrets beyond it stay readable"
            );
        }
        for f in files {
            push(&["--ro-bind".as_ref(), "/dev/null".as_ref(), f.as_os_str()]);
        }
    }
    push(&[
        "--unshare-pid".as_ref(),
        "--die-with-parent".as_ref(),
        "--new-session".as_ref(),
    ]);
    if !policy.network {
        push(&["--unshare-net".as_ref()]);
    }
    let wd = real(&policy.workdir);
    push(&["--chdir".as_ref(), wd.as_os_str()]);
    a
}

/// Keeps the first and last `half` bytes of a stream and counts the rest.
struct HeadTail {
    half: usize,
    head: Vec<u8>,
    tail: std::collections::VecDeque<u8>,
    total: usize,
}

impl HeadTail {
    fn new(max: usize) -> HeadTail {
        HeadTail {
            half: max / 2,
            head: Vec::new(),
            tail: Default::default(),
            total: 0,
        }
    }

    fn push(&mut self, mut buf: &[u8]) {
        self.total += buf.len();
        if self.head.len() < self.half {
            let n = (self.half - self.head.len()).min(buf.len());
            self.head.extend_from_slice(&buf[..n]);
            buf = &buf[n..];
        }
        self.tail.extend(buf);
        while self.tail.len() > self.half {
            self.tail.pop_front();
        }
    }

    fn finish(self) -> String {
        let kept = self.head.len() + self.tail.len();
        let head = String::from_utf8_lossy(&self.head).into_owned();
        if kept == self.total {
            let tail: Vec<u8> = self.tail.into_iter().collect();
            return head + &String::from_utf8_lossy(&tail);
        }
        let tail: Vec<u8> = self.tail.into_iter().collect();
        format!(
            "{head}\n[... {} bytes omitted ...]\n{}",
            self.total - kept,
            String::from_utf8_lossy(&tail)
        )
    }
}

async fn capture(mut r: impl AsyncRead + Unpin, max: usize) -> String {
    let mut ht = HeadTail::new(max);
    let mut buf = [0u8; 8192];
    loop {
        match r.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => ht.push(&buf[..n]),
        }
    }
    ht.finish()
}

#[cfg(unix)]
fn kill_group(pid: u32) {
    use nix::sys::signal::{Signal, killpg};
    use nix::unistd::Pid;
    let _ = killpg(Pid::from_raw(pid as i32), Signal::SIGKILL);
}

#[cfg(not(unix))]
fn kill_group(_pid: u32) {}

/// `/bin/sh -c <command>`; with CPU or file-size limits the limits are set first by a wrapper
/// shell that then runs the command unchanged (`"$1"`), so the command text is never re-quoted.
pub fn shell_argv(policy: &Policy, command: &str) -> Vec<String> {
    let mut limits = String::new();
    if let Some(s) = policy.cpu_seconds {
        limits.push_str(&format!("ulimit -t {s} || exit 125; "));
    }
    if let Some(b) = policy.max_file_bytes {
        // POSIX `ulimit -f` counts 512-byte blocks.
        limits.push_str(&format!(
            "ulimit -f {} || exit 125; ",
            b.div_ceil(512).max(1)
        ));
    }
    if limits.is_empty() {
        return vec!["/bin/sh".into(), "-c".into(), command.into()];
    }
    vec![
        "/bin/sh".into(),
        "-c".into(),
        format!("{limits}exec /bin/sh -c \"$1\""),
        "sh".into(),
        command.into(),
    ]
}

/// Run `command` with `/bin/sh -c` under `policy` using `mechanism`. The command gets its own
/// process group, which is killed on timeout and after the command exits (no leftovers).
pub async fn run(mechanism: &Mechanism, policy: &Policy, command: &str) -> std::io::Result<Output> {
    if !policy.workdir.is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("working folder {} does not exist", policy.workdir.display()),
        ));
    }
    let tmp = tempfile::Builder::new().prefix("lh-sandbox-").tempdir()?;
    let tmp_path = real(tmp.path());
    let argv = shell_argv(policy, command);
    let mut cmd = match mechanism {
        Mechanism::Seatbelt { exe } => {
            let mut c = tokio::process::Command::new(exe);
            c.arg("-p").arg(seatbelt_profile(policy, &tmp_path));
            c.args(&argv);
            c
        }
        Mechanism::Bubblewrap { exe } => {
            let mut c = tokio::process::Command::new(exe);
            c.args(bwrap_args(policy, &tmp_path));
            c.arg("--").args(&argv);
            c
        }
    };
    cmd.current_dir(&policy.workdir)
        .env_clear()
        .envs(policy.env.iter().map(|(k, v)| (k, v)))
        .env("TMPDIR", &tmp_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(unix)]
    cmd.process_group(0);
    let mut child = cmd.spawn()?;
    let pid = child.id().unwrap_or(0);
    let out = tokio::spawn(capture(
        child.stdout.take().expect("stdout"),
        policy.max_output,
    ));
    let err = tokio::spawn(capture(
        child.stderr.take().expect("stderr"),
        policy.max_output,
    ));
    let (status, timed_out) = match tokio::time::timeout(policy.timeout, child.wait()).await {
        Ok(s) => (Some(s?), false),
        Err(_) => (None, true),
    };
    // Kill the whole group: on timeout everything, after a normal exit any background leftovers.
    if pid != 0 {
        kill_group(pid);
    }
    let status = match status {
        Some(s) => s,
        None => child.wait().await?,
    };
    // A process that left the group could keep the pipes open; do not wait for it forever.
    let grace = Duration::from_secs(2);
    let stdout = tokio::time::timeout(grace, out)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    let stderr = tokio::time::timeout(grace, err)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or_default();
    #[cfg(unix)]
    let signal = std::os::unix::process::ExitStatusExt::signal(&status);
    #[cfg(not(unix))]
    let signal = None;
    Ok(Output {
        exit_code: status.code(),
        signal,
        timed_out,
        stdout,
        stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: &str) -> Option<PathBuf> {
        None
    }

    fn ok(_: &Mechanism) -> Result<(), String> {
        Ok(())
    }

    #[test]
    fn secret_env_names() {
        for n in [
            "OPENROUTER_API_KEY",
            "GITHUB_TOKEN",
            "AWS_SECRET_ACCESS_KEY",
            "DB_PASSWORD",
            "SSH_AUTH_SOCK",
        ] {
            assert!(is_secret_env(n), "{n}");
        }
        for n in ["PATH", "HOME", "LANG", "TERM", "LH_HOME", "CARGO_HOME"] {
            assert!(!is_secret_env(n), "{n}");
        }
    }

    #[test]
    fn availability_probe_reports_mechanism_or_what_to_install() {
        let mac = probe_with(Os::Macos, &|_| Some("/usr/bin/sandbox-exec".into()), &ok).unwrap();
        assert!(mac.name().starts_with("Seatbelt"), "{}", mac.name());
        let linux = probe_with(Os::Linux, &|_| Some("/usr/bin/bwrap".into()), &ok).unwrap();
        assert!(linux.name().starts_with("bubblewrap"), "{}", linux.name());
        let e = probe_with(Os::Linux, &none, &ok).unwrap_err();
        assert!(e.message.contains("bubblewrap"), "{e}");
        assert!(e.message.contains("apt install"), "{e}");
        let e = probe_with(Os::Linux, &|_| Some("/usr/bin/bwrap".into()), &|_| {
            Err("setting up uid map: Permission denied".into())
        })
        .unwrap_err();
        assert!(e.message.contains("user namespaces"), "{e}");
        assert!(probe_with(Os::Macos, &none, &ok).is_err());
    }

    #[test]
    fn seatbelt_profile_shape() {
        let mut p = Policy::new("/nonexistent/work");
        p.deny_read = vec!["/nonexistent/home/.ssh".into()];
        let s = seatbelt_profile(&p, Path::new("/nonexistent/tmp"));
        assert!(s.starts_with("(version 1)\n(deny default)"), "{s}");
        assert!(s.contains("(subpath \"/nonexistent/work\")"), "{s}");
        assert!(s.contains("(subpath \"/nonexistent/tmp\")"), "{s}");
        assert!(s.contains("(deny file-read* (subpath \"/nonexistent/home/.ssh\"))"));
        assert!(!s.contains("network"), "{s}");
        p.network = true;
        assert!(seatbelt_profile(&p, Path::new("/t")).contains("(allow network*)"));
        assert_eq!(sb_str(Path::new("/a\"b")), "\"/a\\\"b\"");
    }

    #[test]
    fn bwrap_args_shape() {
        let t = tempfile::tempdir().unwrap();
        let secret = t.path().join(".ssh");
        std::fs::create_dir(&secret).unwrap();
        let mut p = Policy::new(t.path());
        p.deny_read = vec![secret.clone(), t.path().join("missing")];
        let a: Vec<String> = bwrap_args(&p, Path::new("/tmp/x"))
            .into_iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        let s = a.join(" ");
        assert!(
            s.starts_with("--ro-bind / / --dev /dev --proc /proc --tmpfs /tmp"),
            "{s}"
        );
        let secret = real(&secret).display().to_string();
        assert!(s.contains(&format!("--tmpfs {secret}")), "{s}");
        assert!(!s.contains("missing"), "{s}");
        assert!(s.contains("--unshare-net"), "{s}");
        assert!(s.contains("--die-with-parent"), "{s}");
        p.network = true;
        let a = bwrap_args(&p, Path::new("/tmp/x"));
        assert!(!a.iter().any(|x| x == "--unshare-net"));
    }

    #[test]
    fn read_only_shapes() {
        let mut p = Policy::new("/nonexistent/work");
        p.workdir_read_only = true;
        p.readable = Some(vec!["/nonexistent/root".into()]);
        let s = seatbelt_profile(&p, Path::new("/nonexistent/tmp"));
        assert!(!s.contains("(allow file-read*)\n"), "{s}");
        assert!(s.contains("(allow file-read-metadata)"), "{s}");
        assert!(s.contains("(subpath \"/nonexistent/root\")"), "{s}");
        assert!(s.contains("(subpath \"/usr\")"), "{s}");
        let w = s
            .lines()
            .find(|l| l.starts_with("(allow file-write*"))
            .unwrap();
        assert!(!w.contains("/nonexistent/work"), "{w}");
        assert!(w.contains("/nonexistent/tmp"), "{w}");

        let a: Vec<String> = bwrap_args(&p, Path::new("/nonexistent/tmp"))
            .into_iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        let s = a.join(" ");
        assert!(!s.contains("--ro-bind / /"), "{s}");
        assert!(
            s.contains("--ro-bind-try /nonexistent/work /nonexistent/work"),
            "{s}"
        );
        assert!(
            s.contains("--ro-bind-try /nonexistent/root /nonexistent/root"),
            "{s}"
        );
        assert!(!s.contains("--bind /nonexistent/work"), "{s}");
        assert!(
            s.contains("--bind /nonexistent/tmp /nonexistent/tmp"),
            "{s}"
        );
        assert!(s.contains("--unshare-net"), "{s}");
        // read binds come after the /tmp tmpfs
        let tmpfs = s.find("--tmpfs /tmp").unwrap();
        assert!(
            s.find("--ro-bind-try /nonexistent/work").unwrap() > tmpfs,
            "{s}"
        );
    }

    #[test]
    fn secret_names_are_denied() {
        assert!(name_matches(".env", ".env"));
        assert!(name_matches(".env.*", ".env.local"));
        assert!(name_matches("*.pem", "server.pem"));
        assert!(name_matches("id_rsa*", "id_rsa.pub"));
        assert!(!name_matches("*.pem", "pem.txt"));
        assert!(!name_matches(".env", "x.env"));
        assert_eq!(name_regex(".env.*"), "/\\.env\\.[^/]*$");
        let mut p = Policy::new("/nonexistent/work");
        p.deny_names = vec![".env".into()];
        let s = seatbelt_profile(&p, Path::new("/t"));
        assert!(s.contains("(deny file-read* (regex #\"/\\.env$\"))"), "{s}");
        let t = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(t.path().join("a/b")).unwrap();
        std::fs::write(t.path().join("a/b/.env"), "K=V").unwrap();
        std::fs::write(t.path().join("a/ok.txt"), "x").unwrap();
        let (found, cut) = files_named(&[t.path().to_path_buf()], &p.deny_names, 100);
        assert_eq!(found, vec![t.path().join("a/b/.env")]);
        assert!(!cut);
        let (_, cut) = files_named(&[t.path().to_path_buf()], &p.deny_names, 2);
        assert!(cut, "the entry limit is reported");
    }

    /// platform-sandbox "Secret file names are masked in every readable folder on Linux":
    /// the scan covers the working folder and the other readable roots, each folder once.
    #[test]
    fn secret_names_masked_in_every_readable_root() {
        let t = tempfile::tempdir().unwrap();
        let base = real(t.path());
        let work = base.join("root1/work");
        let other = base.join("root2");
        std::fs::create_dir_all(work.join("sub")).unwrap();
        std::fs::create_dir_all(other.join("deep/er")).unwrap();
        std::fs::write(work.join("sub/.env"), "K=V").unwrap();
        std::fs::write(base.join("root1/server.pem"), "PEM").unwrap();
        std::fs::write(other.join("deep/er/id_ed25519"), "KEY").unwrap();
        std::fs::write(other.join("deep/notes.txt"), "x").unwrap();
        let mut p = Policy::new(&work);
        p.workdir_read_only = true;
        // root1 contains the working folder; root2 is elsewhere; a nested root is dropped
        p.readable = Some(vec![base.join("root1"), other.clone(), other.join("deep")]);
        p.deny_names = crate::paths::SECRET_FILE_NAMES
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(
            name_scan_dirs(&p),
            vec![work.clone(), base.join("root1"), other.clone()]
        );
        let s: Vec<String> = bwrap_args(&p, Path::new("/nonexistent/tmp"))
            .into_iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        let s = s.join(" ");
        for f in [
            work.join("sub/.env"),
            base.join("root1/server.pem"),
            other.join("deep/er/id_ed25519"),
        ] {
            let mask = format!("--ro-bind /dev/null {}", f.display());
            assert_eq!(s.matches(&mask).count(), 1, "{mask} in {s}");
        }
        assert!(!s.contains("notes.txt"), "{s}");
    }

    /// platform-sandbox "Installed skills are readable": an exception inside a denied folder is
    /// readable (Seatbelt: allowed after the deny, before the secret names; bwrap: bound after
    /// the mask) and never writable.
    #[test]
    fn read_exceptions_shapes() {
        let t = tempfile::tempdir().unwrap();
        let data = real(t.path()).join("data");
        let skills = data.join("skills");
        std::fs::create_dir_all(skills.join("pdf/scripts")).unwrap();
        std::fs::write(skills.join("pdf/.env"), "K=V").unwrap();
        let mut p = Policy::new("/nonexistent/work");
        p.deny_read = vec![data.clone()];
        p.read_exceptions = vec![skills.clone()];
        p.deny_names = vec![".env".into()];
        let s = seatbelt_profile(&p, Path::new("/nonexistent/tmp"));
        let deny = s
            .find(&format!("(deny file-read* (subpath {})", sb_str(&data)))
            .unwrap();
        let allow = s
            .find(&format!("(allow file-read* (subpath {})", sb_str(&skills)))
            .unwrap();
        let names = s.find("(deny file-read* (regex").unwrap();
        assert!(deny < allow && allow < names, "{s}");
        assert!(
            !s.lines()
                .any(|l| l.starts_with("(allow file-write*") && l.contains("skills")),
            "{s}"
        );
        let a: Vec<String> = bwrap_args(&p, Path::new("/nonexistent/tmp"))
            .into_iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        let a = a.join(" ");
        let mask = a.find(&format!("--tmpfs {}", data.display())).unwrap();
        let bind = a
            .find(&format!("--ro-bind {0} {0}", skills.display()))
            .unwrap();
        let env = a
            .find(&format!(
                "--ro-bind /dev/null {}",
                skills.join("pdf/.env").display()
            ))
            .unwrap();
        assert!(mask < bind && bind < env, "{a}");
        assert!(!a.contains(&format!("--bind {}", skills.display())), "{a}");
    }

    #[test]
    fn shell_argv_wraps_limits() {
        let mut p = Policy::new("/w");
        assert_eq!(shell_argv(&p, "ls"), ["/bin/sh", "-c", "ls"]);
        p.cpu_seconds = Some(20);
        p.max_file_bytes = Some(1024 * 1024);
        let a = shell_argv(&p, "echo \"x\"");
        assert_eq!(a.len(), 5);
        assert!(a[2].contains("ulimit -t 20"), "{}", a[2]);
        assert!(a[2].contains("ulimit -f 2048"), "{}", a[2]);
        assert_eq!(a[4], "echo \"x\"");
    }

    #[test]
    fn head_tail_keeps_both_ends() {
        let mut h = HeadTail::new(8);
        h.push(b"abcdefghijklmnop");
        let s = h.finish();
        assert!(s.starts_with("abcd"), "{s}");
        assert!(s.ends_with("mnop"), "{s}");
        assert!(s.contains("8 bytes omitted"), "{s}");
        let mut h = HeadTail::new(8);
        h.push(b"abc");
        assert_eq!(h.finish(), "abc");
    }
}
