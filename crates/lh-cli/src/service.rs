//! `lh service install|uninstall|status|restart|logs` (spec: service-autostart).

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, bail};
use lh_platform::autostart::{self, ServiceConfig, ServiceManager, State, Status};
use lh_platform::paths::{self, Paths};

/// Lines `lh service logs` prints before following.
pub const TAIL_LINES: usize = 200;

/// Everything the service commands touch, passed in so tests use temp dirs and a fake manager.
pub struct Ctx {
    /// Directory of the service definition (`~/Library/LaunchAgents`, `~/.config/systemd/user`).
    pub dir: PathBuf,
    pub paths: Paths,
    pub home: PathBuf,
    pub lh_home: Option<PathBuf>,
    pub manager: Box<dyn ServiceManager>,
}

impl Ctx {
    /// The real environment and OS service manager.
    pub fn system() -> Ctx {
        let env = paths::Env::from_process();
        let os = paths::Os::current();
        Ctx {
            dir: paths::service_dir(os, &env),
            paths: paths::resolve(os, &env),
            home: env.home.clone(),
            lh_home: env
                .lh_home
                .as_deref()
                .filter(|s| !s.is_empty())
                .map(|h| std::path::absolute(h).unwrap_or_else(|_| PathBuf::from(h))),
            manager: autostart::system_manager(),
        }
    }

    pub fn log_file(&self) -> PathBuf {
        self.paths.logs.join(autostart::LOG_FILE)
    }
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

/// The `lhd` to run: `--lhd <path>` if given, else the `lhd` next to the running `lh`.
pub fn find_lhd(explicit: Option<&Path>, exe: &Path) -> anyhow::Result<PathBuf> {
    let candidate = match explicit {
        Some(p) => p.to_path_buf(),
        None => {
            let exe = exe.canonicalize().unwrap_or_else(|_| exe.to_path_buf());
            exe.parent()
                .context("cannot locate the directory of `lh`")?
                .join("lhd")
        }
    };
    if !is_executable(&candidate) {
        if explicit.is_some() {
            bail!(
                "lhd binary not found or not executable: {}",
                candidate.display()
            );
        }
        bail!(
            "lhd binary not found next to lh: searched {}; build it (`cargo build -p lhd`) or pass --lhd <path>",
            candidate.display()
        );
    }
    Ok(candidate.canonicalize()?)
}

/// Write the definition and (re)start the service. Nothing is written when `lhd` is missing.
pub fn install(ctx: &Ctx, lhd: Option<&Path>, exe: &Path) -> anyhow::Result<PathBuf> {
    let lhd = find_lhd(lhd, exe)?;
    let cfg = ServiceConfig {
        lhd,
        logs: ctx.paths.logs.clone(),
        home: ctx.home.clone(),
        log_level: "info".into(),
        lh_home: ctx.lh_home.clone(),
    };
    Ok(autostart::install(&ctx.dir, ctx.manager.as_ref(), &cfg)?)
}

/// Stop, unregister and delete the definition; data stays.
pub fn uninstall(ctx: &Ctx) -> anyhow::Result<String> {
    Ok(if autostart::uninstall(&ctx.dir, ctx.manager.as_ref())? {
        format!(
            "service removed; your data is kept in {}",
            ctx.paths.data.display()
        )
    } else {
        "service is not installed".to_string()
    })
}

pub fn restart(ctx: &Ctx) -> anyhow::Result<()> {
    let s = autostart::status(&ctx.dir, ctx.manager.as_ref())?;
    if !s.installed {
        bail!("service is not installed. Install it with: lh service install");
    }
    if s.state == State::NotLoaded {
        ctx.manager.load(&s.definition)?;
    } else {
        ctx.manager.restart()?;
    }
    Ok(())
}

pub fn status(ctx: &Ctx) -> anyhow::Result<Status> {
    Ok(autostart::status(&ctx.dir, ctx.manager.as_ref())?)
}

/// Human-readable state, e.g. `running (pid 42)`.
pub fn state_text(state: State) -> String {
    match state {
        State::Running { pid: Some(p) } => format!("running (pid {p})"),
        State::Running { pid: None } => "running".into(),
        State::Stopped => "not running".into(),
        State::NotLoaded => "not loaded".into(),
    }
}

/// `lh service status` text (without the daemon reachability line).
pub fn status_text(s: &Status) -> String {
    if !s.installed {
        return "service: not installed. Install it with: lh service install\n".into();
    }
    let program = s
        .program
        .as_ref()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "?".into());
    let hint = match s.state {
        State::Running { .. } => "",
        State::Stopped => "\nhint: see `lh service logs`; restart with `lh service restart`",
        State::NotLoaded => "\nhint: start it with `lh service restart`",
    };
    format!(
        "service: installed ({})\nbinary:  {program}\nstate:   {}{hint}\n",
        s.definition.display(),
        state_text(s.state),
    )
}

/// The last `n` lines of `text`.
pub fn last_lines(text: &str, n: usize) -> &str {
    let mut idx = text.len();
    let body = text.strip_suffix('\n').unwrap_or(text);
    let mut count = 0;
    for (i, c) in body.char_indices().rev() {
        if c == '\n' {
            count += 1;
            if count == n {
                idx = i + 1;
                break;
            }
        }
    }
    if count < n { text } else { &text[idx..] }
}

/// Print the last [`TAIL_LINES`] lines of the daemon log, then follow it if asked.
pub fn logs(path: &Path, follow: bool) -> anyhow::Result<()> {
    let mut out = std::io::stdout().lock();
    let mut pos = match std::fs::read(path) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            out.write_all(last_lines(&text, TAIL_LINES).as_bytes())?;
            bytes.len() as u64
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if !follow {
                println!(
                    "no daemon log yet at {} (is the service installed? `lh service status`)",
                    path.display()
                );
                return Ok(());
            }
            0
        }
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
    };
    out.flush()?;
    if !follow {
        return Ok(());
    }
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let Ok(mut f) = std::fs::File::open(path) else {
            continue;
        };
        let len = f.metadata()?.len();
        if len < pos {
            pos = 0; // rotated
        }
        if len > pos {
            f.seek(SeekFrom::Start(pos))?;
            let mut buf = Vec::new();
            f.read_to_end(&mut buf)?;
            pos += buf.len() as u64;
            out.write_all(&buf)?;
            out.flush()?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lh_platform::autostart::fake::FakeRunner;
    use lh_platform::autostart::{Launchd, Systemd};

    struct Env {
        t: tempfile::TempDir,
        runner: FakeRunner,
        ctx: Ctx,
    }

    impl Env {
        fn new(os: paths::Os) -> Env {
            let t = tempfile::tempdir().unwrap();
            let runner = FakeRunner::new();
            let manager: Box<dyn ServiceManager> = match os {
                paths::Os::Macos => {
                    let mut l = Launchd::new(Box::new(runner.clone()), 501);
                    l.poll = Duration::ZERO;
                    Box::new(l)
                }
                paths::Os::Linux => Box::new(Systemd::new(Box::new(runner.clone()))),
            };
            let home = t.path().join("home");
            let penv = paths::Env {
                home: home.clone(),
                ..Default::default()
            };
            let ctx = Ctx {
                dir: paths::service_dir(os, &penv),
                paths: paths::resolve(os, &penv),
                home,
                lh_home: None,
                manager,
            };
            Env { t, runner, ctx }
        }

        /// A fake `lh` with an executable `lhd` next to it in `<tmp>/<bin>`; returns `lh`.
        fn binaries(&self, bin: &str) -> PathBuf {
            let dir = self.t.path().join(bin);
            std::fs::create_dir_all(&dir).unwrap();
            let lh = dir.join("lh");
            std::fs::write(&lh, "").unwrap();
            let lhd = dir.join("lhd");
            std::fs::write(&lhd, "#!/bin/sh\n").unwrap();
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&lhd, std::fs::Permissions::from_mode(0o755)).unwrap();
            }
            lh
        }

        fn lhd(&self, bin: &str) -> PathBuf {
            self.t.path().join(bin).join("lhd").canonicalize().unwrap()
        }
    }

    /// service-autostart "Install on macOS": the plist with RunAtLoad and KeepAlive is written,
    /// bootstrapped into `gui/<uid>`, and the service reports running. (`lh status` against the
    /// real launchd is the live check, tasks.md 4.2.)
    #[test]
    fn install_on_macos() {
        let e = Env::new(paths::Os::Macos);
        let lh = e.binaries("bin");
        let plist = install(&e.ctx, None, &lh).unwrap();
        assert_eq!(
            plist,
            e.t.path()
                .join("home/Library/LaunchAgents/dev.littlehelper.lhd.plist")
        );
        let text = std::fs::read_to_string(&plist).unwrap();
        assert!(text.contains("<key>RunAtLoad</key>\n\t<true/>"), "{text}");
        assert!(text.contains("<key>KeepAlive</key>"), "{text}");
        assert!(
            text.contains(&format!("<string>{}</string>", e.lhd("bin").display())),
            "{text}"
        );
        assert!(
            text.contains("home/Library/Logs/Little Helper/lhd.log</string>"),
            "{text}"
        );
        assert_eq!(
            e.runner.calls(),
            [
                "launchctl print gui/501/dev.littlehelper.lhd".to_string(),
                format!("launchctl bootstrap gui/501 {}", plist.display()),
            ]
        );
        let s = status(&e.ctx).unwrap();
        let pid = e.runner.pid();
        assert_eq!(s.state, State::Running { pid: Some(pid) });
        let out = status_text(&s);
        assert!(out.contains(&format!("running (pid {pid})")), "{out}");
        assert!(out.contains(&e.lhd("bin").display().to_string()), "{out}");
    }

    /// service-autostart "Reinstall updates": a second install with another `--lhd` rewrites
    /// the definition and restarts the service.
    #[test]
    fn reinstall_updates() {
        for os in [paths::Os::Macos, paths::Os::Linux] {
            let e = Env::new(os);
            let lh = e.binaries("old");
            e.binaries("new");
            let def = install(&e.ctx, None, &lh).unwrap();
            let first_pid = e.runner.pid();
            e.runner.clear();
            let new = e.lhd("new");
            install(&e.ctx, Some(&new), &lh).unwrap();
            let s = status(&e.ctx).unwrap();
            assert_eq!(s.program.as_ref(), Some(&new), "{os:?}");
            let text = std::fs::read_to_string(&def).unwrap();
            assert!(!text.contains(&e.lhd("old").display().to_string()));
            assert!(
                matches!(s.state, State::Running { pid: Some(p) } if p != first_pid),
                "{os:?}: not restarted: {:?}",
                s.state
            );
            let calls = e.runner.calls();
            let stop = match os {
                paths::Os::Macos => "launchctl bootout gui/501/dev.littlehelper.lhd",
                paths::Os::Linux => "systemctl --user disable --now little-helper.service",
            };
            assert!(calls.iter().any(|c| c == stop), "{os:?}: {calls:?}");
        }
    }

    /// service-autostart "Missing lhd binary": the error names the searched path and nothing
    /// is written or registered.
    #[test]
    fn missing_lhd_binary() {
        let e = Env::new(paths::Os::Macos);
        let dir = e.t.path().join("empty");
        std::fs::create_dir_all(&dir).unwrap();
        let lh = dir.join("lh");
        std::fs::write(&lh, "").unwrap();
        let err = install(&e.ctx, None, &lh).unwrap_err().to_string();
        let searched = dir.canonicalize().unwrap().join("lhd");
        assert!(err.contains(&searched.display().to_string()), "{err}");
        assert!(err.contains("--lhd"), "{err}");
        assert!(!e.ctx.dir.exists(), "nothing written");
        assert!(!e.ctx.paths.logs.exists(), "nothing written");
        assert!(e.runner.calls().is_empty(), "{:?}", e.runner.calls());
        // An explicit --lhd that does not exist is named too.
        let bad = e.t.path().join("nope/lhd");
        let err = install(&e.ctx, Some(&bad), &lh).unwrap_err().to_string();
        assert!(err.contains(&bad.display().to_string()), "{err}");
    }

    /// service-autostart "Uninstall keeps data": the definition is gone, the daemon stopped,
    /// `lh.db` still there.
    #[test]
    fn uninstall_keeps_data() {
        for os in [paths::Os::Macos, paths::Os::Linux] {
            let e = Env::new(os);
            let lh = e.binaries("bin");
            std::fs::create_dir_all(&e.ctx.paths.data).unwrap();
            let db = e.ctx.paths.data.join("lh.db");
            std::fs::write(&db, "db").unwrap();
            let def = install(&e.ctx, None, &lh).unwrap();
            let msg = uninstall(&e.ctx).unwrap();
            assert!(msg.contains("kept"), "{msg}");
            assert!(!def.exists(), "{os:?}: definition still there");
            assert!(!e.runner.is_loaded(), "{os:?}: daemon still running");
            assert_eq!(status(&e.ctx).unwrap().state, State::NotLoaded);
            assert_eq!(std::fs::read_to_string(&db).unwrap(), "db");
            assert_eq!(uninstall(&e.ctx).unwrap(), "service is not installed");
        }
    }

    /// service-autostart "Not installed".
    #[test]
    fn not_installed() {
        let e = Env::new(paths::Os::Linux);
        let s = status(&e.ctx).unwrap();
        assert!(!s.installed);
        let out = status_text(&s);
        assert!(out.contains("not installed"), "{out}");
        assert!(out.contains("lh service install"), "{out}");
        let err = restart(&e.ctx).unwrap_err().to_string();
        assert!(err.contains("lh service install"), "{err}");
    }

    #[test]
    fn restart_uses_manager() {
        let e = Env::new(paths::Os::Macos);
        let lh = e.binaries("bin");
        install(&e.ctx, None, &lh).unwrap();
        let before = e.runner.pid();
        restart(&e.ctx).unwrap();
        assert!(
            e.runner
                .calls()
                .contains(&"launchctl kickstart -k gui/501/dev.littlehelper.lhd".to_string())
        );
        assert_ne!(e.runner.pid(), before);
    }

    #[test]
    fn last_lines_of_log() {
        assert_eq!(last_lines("a\nb\nc\n", 2), "b\nc\n");
        assert_eq!(last_lines("a\nb\nc", 2), "b\nc");
        assert_eq!(last_lines("a\nb\n", 5), "a\nb\n");
        assert_eq!(last_lines("", 3), "");
        let many: String = (0..300).map(|i| format!("{i}\n")).collect();
        let tail = last_lines(&many, TAIL_LINES);
        assert_eq!(tail.lines().count(), 200);
        assert!(tail.starts_with("100\n"));
    }
}
