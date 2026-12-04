//! `lh service install|update|uninstall|status|restart|logs` (spec: service-autostart).

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, bail};
use lh_platform::autostart::{self, State, Status};

/// Lines `lh service logs` prints before following.
pub const TAIL_LINES: usize = 200;

use lh_client::service::is_executable;
pub use lh_client::service::{Ctx, Pinned};
use lh_platform::paths::Os;
use lh_platform::signing::{BinaryInfo, DevSigner};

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

/// Copy `lhd` to the pinned location, write the definition for the copy and (re)start the
/// service. Nothing is written when `lhd` is missing or refused (macOS: ad-hoc/unsigned without
/// `allow_unsigned`). Tests only; `lh` signs ([`install_signed`]).
#[cfg(test)]
pub fn install(
    ctx: &Ctx,
    lhd: Option<&Path>,
    exe: &Path,
    allow_unsigned: bool,
) -> anyhow::Result<(PathBuf, Pinned)> {
    install_signed(ctx, lhd, exe, allow_unsigned, None)
}

/// [`install`] that signs an ad-hoc/unsigned `lhd` with `signer` instead of refusing it.
pub fn install_signed(
    ctx: &Ctx,
    lhd: Option<&Path>,
    exe: &Path,
    allow_unsigned: bool,
    signer: Option<&DevSigner>,
) -> anyhow::Result<(PathBuf, Pinned)> {
    let lhd = find_lhd(lhd, exe)?;
    let sign = signer.map(sign_fn);
    lh_client::service::install_with(
        ctx,
        &lhd,
        allow_unsigned,
        sign.as_ref().map(|f| f as lh_client::service::Signer<'_>),
    )
}

// How `lh` signs the pinned copy, shared with the desktop app's «Обновить службу».
pub use lh_client::service::{LHD_IDENTIFIER, sign_fn, system_signer};

/// Replace the pinned copy with `lhd` (default: the one next to `lh`) and restart the service,
/// only when the build differs. Tests only; `lh` signs ([`update_signed`]).
#[cfg(test)]
pub fn update(
    ctx: &Ctx,
    lhd: Option<&Path>,
    exe: &Path,
    allow_unsigned: bool,
) -> anyhow::Result<Pinned> {
    update_signed(ctx, lhd, exe, allow_unsigned, None)
}

/// [`update`] that signs an ad-hoc/unsigned `lhd` with `signer` instead of refusing it
/// (spec: service-autostart "Sign ad-hoc builds on update").
pub fn update_signed(
    ctx: &Ctx,
    lhd: Option<&Path>,
    exe: &Path,
    allow_unsigned: bool,
    signer: Option<&DevSigner>,
) -> anyhow::Result<Pinned> {
    let lhd = find_lhd(lhd, exe)?;
    let sign = signer.map(sign_fn);
    lh_client::service::update_with(
        ctx,
        &lhd,
        allow_unsigned,
        sign.as_ref().map(|f| f as lh_client::service::Signer<'_>),
    )
}

/// What `lh service install|update` prints about the copy.
pub fn pinned_text(p: &Pinned, os: Os) -> String {
    let mut out = String::new();
    if !p.changed {
        out.push_str(&format!(
            "binary:  {} is already this build ({}); not replaced\n",
            p.path.display(),
            p.new.summary()
        ));
        if let Some(n) = p.permission_note(os) {
            out.push_str(&n);
            out.push('\n');
        }
        return out;
    }
    if let Some(old) = &p.old {
        out.push_str(&format!("old:     {}\n", old.summary()));
    }
    if p.signed {
        out.push_str(&format!(
            "signed:  {} is not dev-signed; signed the pinned copy as {LHD_IDENTIFIER} with the dev identity\n",
            p.source.display()
        ));
    }
    out.push_str(&format!(
        "new:     {} (copied from {})\nbinary:  {}\n",
        p.new.summary(),
        p.source.display(),
        p.path.display()
    ));
    if let Some(w) = p.keychain_warning(os) {
        out.push_str(&w);
        out.push('\n');
    }
    if let Some(n) = p.permission_note(os) {
        out.push_str(&n);
        out.push('\n');
    }
    out
}

/// Which binary the service runs, and whether a newer build waits next to `lh`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BinaryReport {
    /// The `lhd` the definition runs.
    pub program: PathBuf,
    /// Whether `program` is the pinned copy (`<data>/bin/lhd`).
    pub pinned: bool,
    pub info: BinaryInfo,
    /// A build (e.g. `target/debug/lhd`) modified after the running copy and with another code
    /// hash: `lh service update` would switch to it.
    pub newer_build: Option<(PathBuf, BinaryInfo)>,
}

fn modified(p: &Path) -> Option<std::time::SystemTime> {
    p.metadata().ok()?.modified().ok()
}

/// Inspect the binary of an installed service; `candidate` is the build `lh service update`
/// would take (the `lhd` next to `lh`).
pub fn binary_report(ctx: &Ctx, s: &Status, candidate: Option<&Path>) -> Option<BinaryReport> {
    let program = s.program.clone()?;
    let os = ctx.os();
    let pinned = program == ctx.pinned_lhd();
    let info = (ctx.probe)(os, &program);
    let newer_build = candidate
        .filter(|c| *c != program.as_path())
        .filter(|c| match (modified(c), modified(&program)) {
            (Some(c), Some(p)) => c > p,
            (Some(_), None) => true,
            _ => false,
        })
        .map(|c| (c.to_path_buf(), (ctx.probe)(os, c)))
        .filter(|(_, ci)| ci.code_hash.is_none() || ci.code_hash != info.code_hash);
    Some(BinaryReport {
        program,
        pinned,
        info,
        newer_build,
    })
}

/// Lines about the binary for `lh service status` (and the doctor message).
pub fn binary_text(r: &BinaryReport) -> String {
    let mut out = format!("build:   {}\n", r.info.summary());
    if !r.pinned {
        out.push_str("warning: the service runs a build path, not a pinned copy: every rebuild changes what it runs (on macOS: Keychain dialogs). Pin it with `lh service install`\n");
    }
    if let Some((path, info)) = &r.newer_build {
        out.push_str(&format!(
            "newer:   {} ({}) is newer than the installed copy; switch with `lh service update`\n",
            path.display(),
            info.summary()
        ));
    }
    out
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
    use lh_platform::autostart::{Launchd, ServiceManager, Systemd};
    use lh_platform::paths;

    /// Fake [`lh_client::service::Probe`]: a script containing `adhoc` is ad-hoc signed, any
    /// other file dev-signed; the code hash is the content hash.
    fn fake_probe(os: paths::Os, p: &Path) -> BinaryInfo {
        use lh_platform::signing::{Signature, content_hash};
        let text = std::fs::read_to_string(p).unwrap_or_default();
        BinaryInfo {
            version: Some("lhd 0.0.1".into()),
            signature: (os == paths::Os::Macos).then(|| {
                Ok(if text.contains("adhoc") {
                    Signature::AdHoc
                } else {
                    Signature::Certificate {
                        identifier: "dev.littlehelper.lhd".into(),
                    }
                })
            }),
            code_hash: content_hash(p).ok().map(|h| format!("content:{h}")),
        }
    }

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
                probe: fake_probe,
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
            std::fs::write(&lhd, format!("#!/bin/sh\n# {bin}\n")).unwrap();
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

        fn pinned(&self) -> PathBuf {
            self.ctx.pinned_lhd()
        }
    }

    /// service-autostart "Install on macOS": the plist with RunAtLoad and KeepAlive is written,
    /// bootstrapped into `gui/<uid>`, and the service reports running. (`lh status` against the
    /// real launchd is the live check, tasks.md 4.2.)
    #[test]
    fn install_on_macos() {
        let e = Env::new(paths::Os::Macos);
        let lh = e.binaries("bin");
        let (plist, pinned) = install(&e.ctx, None, &lh, false).unwrap();
        assert!(pinned.changed);
        assert_eq!(
            plist,
            e.t.path()
                .join("home/Library/LaunchAgents/dev.littlehelper.lhd.plist")
        );
        let text = std::fs::read_to_string(&plist).unwrap();
        assert!(text.contains("<key>RunAtLoad</key>\n\t<true/>"), "{text}");
        assert!(text.contains("<key>KeepAlive</key>"), "{text}");
        assert!(
            text.contains(&format!("<string>{}</string>", e.pinned().display())),
            "{text}"
        );
        assert!(
            e.pinned()
                .ends_with("home/Library/Application Support/Little Helper/bin/lhd")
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
        assert!(out.contains(&e.pinned().display().to_string()), "{out}");
    }

    /// service-autostart "Reinstall updates": a second install with another `--lhd` replaces
    /// the pinned copy, the definition keeps pointing at the copy, and the service is restarted.
    #[test]
    fn reinstall_updates() {
        for os in [paths::Os::Macos, paths::Os::Linux] {
            let e = Env::new(os);
            let lh = e.binaries("old");
            e.binaries("new");
            let (def, _) = install(&e.ctx, None, &lh, false).unwrap();
            let first_pid = e.runner.pid();
            e.runner.clear();
            let new = e.lhd("new");
            let (_, pinned) = install(&e.ctx, Some(&new), &lh, false).unwrap();
            assert!(pinned.changed);
            let s = status(&e.ctx).unwrap();
            assert_eq!(s.program, Some(e.pinned()), "{os:?}");
            assert_eq!(
                std::fs::read(e.pinned()).unwrap(),
                std::fs::read(&new).unwrap()
            );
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

    /// service-autostart "Install pins a copy": the definition runs `<data>/bin/lhd`, and a later
    /// rebuild at the build path does not change the pinned copy.
    #[test]
    fn install_pins_a_copy() {
        for os in [paths::Os::Macos, paths::Os::Linux] {
            let e = Env::new(os);
            let lh = e.binaries("target");
            install(&e.ctx, None, &lh, false).unwrap();
            let s = status(&e.ctx).unwrap();
            assert_eq!(s.program, Some(e.pinned()), "{os:?}");
            assert_ne!(e.pinned(), e.lhd("target"));
            // A rebuild: the build path changes, the pinned copy does not.
            let before = std::fs::read(e.pinned()).unwrap();
            std::fs::write(e.lhd("target"), "#!/bin/sh\n# rebuilt\n").unwrap();
            assert_eq!(std::fs::read(e.pinned()).unwrap(), before);
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = std::fs::metadata(e.pinned()).unwrap().permissions().mode();
                assert_eq!(mode & 0o777, 0o755);
            }
        }
    }

    /// service-autostart "Ad-hoc build refused on macOS": nothing is written or registered;
    /// `--allow-unsigned` installs it; Linux does not check signatures.
    #[test]
    fn adhoc_build_refused_on_macos() {
        let e = Env::new(paths::Os::Macos);
        let lh = e.binaries("bin");
        std::fs::write(e.lhd("bin"), "#!/bin/sh\n# adhoc\n").unwrap();
        let err = format!("{:#}", install(&e.ctx, None, &lh, false).unwrap_err());
        assert!(err.contains("ad-hoc"), "{err}");
        assert!(err.contains("scripts/build-dev.sh"), "{err}");
        assert!(err.contains("--allow-unsigned"), "{err}");
        assert!(!e.pinned().exists(), "nothing copied");
        assert!(!e.ctx.dir.exists(), "nothing written");
        assert!(e.runner.calls().is_empty(), "{:?}", e.runner.calls());
        let (_, p) = install(&e.ctx, None, &lh, true).unwrap();
        assert!(p.changed && e.pinned().exists());

        let l = Env::new(paths::Os::Linux);
        let lh = l.binaries("bin");
        std::fs::write(l.lhd("bin"), "#!/bin/sh\n# adhoc\n").unwrap();
        install(&l.ctx, None, &lh, false).unwrap();
    }

    /// service-autostart "Update replaces the copy only on request": without changes nothing is
    /// replaced or restarted; after a rebuild `update` prints old and new hash and restarts.
    #[test]
    fn update_replaces_the_copy_only_on_request() {
        let e = Env::new(paths::Os::Macos);
        let lh = e.binaries("target");
        install(&e.ctx, None, &lh, false).unwrap();
        e.runner.clear();
        let same = update(&e.ctx, None, &lh, false).unwrap();
        assert!(!same.changed);
        assert!(e.runner.calls().iter().all(|c| !c.contains("kickstart")));
        assert!(pinned_text(&same, paths::Os::Macos).contains("not replaced"));

        std::fs::write(e.lhd("target"), "#!/bin/sh\n# rebuilt\n").unwrap();
        let pid = e.runner.pid();
        let p = update(&e.ctx, None, &lh, false).unwrap();
        assert!(p.changed);
        assert_ne!(p.old.as_ref().unwrap().code_hash, p.new.code_hash);
        assert_eq!(
            std::fs::read_to_string(e.pinned()).unwrap(),
            "#!/bin/sh\n# rebuilt\n"
        );
        assert_ne!(e.runner.pid(), pid, "restarted");
        let out = pinned_text(&p, paths::Os::Macos);
        let (old, new) = (
            p.old.as_ref().unwrap().code_hash.clone().unwrap(),
            p.new.code_hash.clone().unwrap(),
        );
        assert!(out.contains(&old) && out.contains(&new), "{out}");
        assert!(out.contains("lhd 0.0.1"), "{out}");
        assert!(out.contains("Keychain"), "{out}");
        assert!(!pinned_text(&p, paths::Os::Linux).contains("Keychain"));

        // An ad-hoc rebuild is refused by update too, and the copy stays.
        std::fs::write(e.lhd("target"), "#!/bin/sh\n# adhoc\n").unwrap();
        assert!(update(&e.ctx, None, &lh, false).is_err());
        assert_eq!(
            std::fs::read_to_string(e.pinned()).unwrap(),
            "#!/bin/sh\n# rebuilt\n"
        );

        // Not installed: update refuses.
        let n = Env::new(paths::Os::Linux);
        let lh = n.binaries("bin");
        let err = update(&n.ctx, None, &lh, false).unwrap_err().to_string();
        assert!(err.contains("lh service install"), "{err}");
        assert!(!n.pinned().exists());
    }

    /// A fake `security` that knows the dev identity (or not) and a fake `codesign` that turns
    /// the `adhoc` marker of a fake binary into a dev signature and logs its arguments.
    #[cfg(unix)]
    fn fake_signer(e: &Env, identity: bool) -> (DevSigner, PathBuf) {
        use std::os::unix::fs::PermissionsExt;
        let dir = e.t.path().join("fake-tools");
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("codesign.log");
        let script = |name: &str, body: String| {
            let p = dir.join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p
        };
        let security = script(
            if identity {
                "security"
            } else {
                "security-none"
            },
            if identity {
                "echo '  1) 0123456789ABCDEF0123456789ABCDEF01234567 \"Little Helper Dev\" (CSSMERR_TP_NOT_TRUSTED)'".into()
            } else {
                "echo '     0 identities found'".into()
            },
        );
        let codesign = script(
            "codesign",
            format!(
                "echo \"$@\" >> '{log}'\nfor f; do :; done\nsed 's/adhoc/devsigned/' \"$f\" > \"$f.s\" && cat \"$f.s\" > \"$f\" && rm \"$f.s\"",
                log = log.display()
            ),
        );
        (
            DevSigner {
                security,
                codesign,
                identity: lh_platform::signing::DEV_IDENTITY.into(),
            },
            log,
        )
    }

    /// service-autostart "Sign ad-hoc builds on update": with the dev identity an ad-hoc build is
    /// signed (the copy, not the build) and installed; the same build again changes nothing;
    /// without the identity it is refused unless `--allow-unsigned`.
    #[cfg(unix)]
    #[test]
    fn sign_adhoc_builds_on_update() {
        let e = Env::new(paths::Os::Macos);
        let lh = e.binaries("target");
        install(&e.ctx, None, &lh, false).unwrap();
        e.runner.clear();
        std::fs::write(e.lhd("target"), "#!/bin/sh\n# adhoc rebuilt\n").unwrap();
        let (signer, log) = fake_signer(&e, true);
        let p = update_signed(&e.ctx, None, &lh, false, Some(&signer)).unwrap();
        assert!(p.changed && p.signed);
        assert_eq!(
            std::fs::read_to_string(e.pinned()).unwrap(),
            "#!/bin/sh\n# devsigned rebuilt\n"
        );
        assert_eq!(
            std::fs::read_to_string(e.lhd("target")).unwrap(),
            "#!/bin/sh\n# adhoc rebuilt\n",
            "the build output is not modified"
        );
        let args = std::fs::read_to_string(&log).unwrap();
        assert!(
            args.contains("--sign 0123456789ABCDEF0123456789ABCDEF01234567 --identifier dev.littlehelper.lhd --options runtime --entitlements"),
            "{args}"
        );
        assert!(
            e.runner.calls().iter().any(|c| c.contains("kickstart")),
            "{:?}",
            e.runner.calls()
        );
        let out = pinned_text(&p, paths::Os::Macos);
        assert!(out.contains("signed the pinned copy"), "{out}");
        assert!(!e.pinned().parent().unwrap().join(".lhd.new").exists());

        // The same build again: signed copy has the pinned code hash, nothing replaced.
        e.runner.clear();
        let again = update_signed(&e.ctx, None, &lh, false, Some(&signer)).unwrap();
        assert!(!again.changed);
        assert!(e.runner.calls().iter().all(|c| !c.contains("kickstart")));
        assert!(!e.pinned().parent().unwrap().join(".lhd.new").exists());

        // No identity: refused, with the dev-cert hint, and the copy stays.
        std::fs::write(e.lhd("target"), "#!/bin/sh\n# adhoc third\n").unwrap();
        let (none, _) = fake_signer(&e, false);
        let err = format!(
            "{:#}",
            update_signed(&e.ctx, None, &lh, false, Some(&none)).unwrap_err()
        );
        assert!(
            err.contains("--allow-unsigned") && err.contains("scripts/dev-cert.sh"),
            "{err}"
        );
        assert_eq!(
            std::fs::read_to_string(e.pinned()).unwrap(),
            "#!/bin/sh\n# devsigned rebuilt\n"
        );
        assert!(!e.pinned().parent().unwrap().join(".lhd.new").exists());
        // `--allow-unsigned` takes it as it is.
        let p = update_signed(
            &e.ctx,
            None,
            &lh,
            true,
            system_signer(paths::Os::Macos, true).as_ref(),
        )
        .unwrap();
        assert!(p.changed && !p.signed);
        assert!(system_signer(paths::Os::Linux, false).is_none());
        assert!(system_signer(paths::Os::Macos, false).is_some());
    }

    /// The real probe, except that an ad-hoc signature with the `lhd` identifier counts as the
    /// dev certificate: [`plain_cargo_build_is_signed_on_update`] signs ad hoc because a test
    /// has no certificate (and must not touch the user's keychain).
    #[cfg(target_os = "macos")]
    fn real_probe_adhoc_as_dev(os: paths::Os, p: &Path) -> BinaryInfo {
        use lh_platform::signing::Signature;
        let mut info = lh_platform::signing::describe(os, p);
        let out = std::process::Command::new("/usr/bin/codesign")
            .args(["-d", "-v"])
            .arg(p)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stderr);
        if text.contains(&format!("Identifier={LHD_IDENTIFIER}"))
            && matches!(info.signature, Some(Ok(Signature::AdHoc)))
        {
            info.signature = Some(Ok(Signature::Certificate {
                identifier: LHD_IDENTIFIER.into(),
            }));
        }
        info
    }

    /// service-autostart "Sign ad-hoc builds on update", end to end on macOS: a real
    /// linker-signed (ad-hoc) Mach-O as a plain `cargo build` leaves it, the real signature
    /// probe, and a `codesign` stand-in that runs the real `/usr/bin/codesign` with exactly the
    /// arguments `lh` passes (ad hoc instead of the identity, so no keychain). The pinned copy
    /// carries the identifier, hardened runtime and entitlements; the build is untouched; the
    /// same build again keeps the pinned copy (same real cdhash) without a restart.
    #[cfg(target_os = "macos")]
    #[test]
    fn plain_cargo_build_is_signed_on_update() {
        use std::os::unix::fs::PermissionsExt;
        let mut e = Env::new(paths::Os::Macos);
        e.ctx.probe = real_probe_adhoc_as_dev;
        let lh = e.binaries("target");
        let build = e.lhd("target");
        std::fs::copy(std::env::current_exe().unwrap(), &build).unwrap();
        let before = std::fs::read(&build).unwrap();
        let src = lh_platform::signing::describe(paths::Os::Macos, &build);
        assert!(
            matches!(
                src.signature,
                Some(Ok(lh_platform::signing::Signature::AdHoc))
            ),
            "a cargo build is ad-hoc signed: {:?}",
            src.signature
        );
        install(&e.ctx, None, &lh, true).unwrap();
        e.runner.clear();
        let (mut signer, log) = fake_signer(&e, true);
        let real = e.t.path().join("fake-tools/codesign-real");
        std::fs::write(
            &real,
            format!(
                "#!/bin/sh\necho \"$@\" >> '{log}'\n[ \"$1\" = --force ] && [ \"$2\" = --sign ] || exit 2\nshift 3\nexec /usr/bin/codesign --force --sign - \"$@\"\n",
                log = log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o755)).unwrap();
        signer.codesign = real;
        let p = update_signed(&e.ctx, None, &lh, false, Some(&signer)).unwrap();
        assert!(p.changed && p.signed, "{p:?}");
        assert_eq!(
            std::fs::read(&build).unwrap(),
            before,
            "the build is untouched"
        );
        let shown = std::process::Command::new("/usr/bin/codesign")
            .args(["-d", "-v", "--entitlements", "-"])
            .arg(e.pinned())
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&shown.stdout),
            String::from_utf8_lossy(&shown.stderr)
        );
        assert!(text.contains("Identifier=dev.littlehelper.lhd"), "{text}");
        assert!(text.contains("runtime"), "hardened runtime: {text}");
        assert!(
            text.contains("com.apple.security.personal-information.calendars"),
            "lhd entitlements: {text}"
        );
        let args = std::fs::read_to_string(&log).unwrap();
        assert!(args.contains(".lhd.new"), "signs the copy: {args}");
        assert!(!args.contains("/target/lhd"), "never the build: {args}");
        assert!(
            e.runner.calls().iter().any(|c| c.contains("kickstart")),
            "{:?}",
            e.runner.calls()
        );
        e.runner.clear();
        let again = update_signed(&e.ctx, None, &lh, false, Some(&signer)).unwrap();
        assert!(!again.changed, "same build, same cdhash: {again:?}");
        assert!(e.runner.calls().iter().all(|c| !c.contains("kickstart")));
    }

    /// service-autostart "Update migrates an unpinned service": a definition that runs the build
    /// path is rewritten to the pinned copy.
    #[test]
    fn update_migrates_an_unpinned_service() {
        let e = Env::new(paths::Os::Linux);
        let lh = e.binaries("target");
        let cfg = lh_platform::autostart::ServiceConfig {
            lhd: e.lhd("target"),
            logs: e.ctx.paths.logs.clone(),
            home: e.ctx.home.clone(),
            log_level: "info".into(),
            lh_home: None,
        };
        autostart::install(&e.ctx.dir, e.ctx.manager.as_ref(), &cfg).unwrap();
        let s = status(&e.ctx).unwrap();
        let r = binary_report(&e.ctx, &s, None).unwrap();
        assert!(!r.pinned);
        assert!(binary_text(&r).contains("lh service install"));
        let p = update(&e.ctx, None, &lh, false).unwrap();
        assert_eq!(status(&e.ctx).unwrap().program, Some(e.pinned()));
        // fix-calendar-access "Update names a moved service binary"
        assert_eq!(p.moved_from, Some(e.lhd("target")));
        let mac = pinned_text(&p, paths::Os::Macos);
        assert!(mac.contains("moved from"), "{mac}");
        assert!(mac.contains("lh calendar connect eventkit"), "{mac}");
        assert!(!pinned_text(&p, paths::Os::Linux).contains("moved from"));
        // the next update keeps the path: no note
        let again = update(&e.ctx, None, &lh, false).unwrap();
        assert_eq!(again.moved_from, None);
        assert!(!pinned_text(&again, paths::Os::Macos).contains("moved from"));
    }

    /// service-autostart "Status shows a newer build".
    #[test]
    fn status_shows_a_newer_build() {
        let e = Env::new(paths::Os::Macos);
        let lh = e.binaries("target");
        install(&e.ctx, None, &lh, false).unwrap();
        let s = status(&e.ctx).unwrap();
        let build = e.lhd("target");
        let r = binary_report(&e.ctx, &s, Some(&build)).unwrap();
        assert!(r.pinned);
        assert_eq!(r.newer_build, None, "same build: nothing newer");
        let text = binary_text(&r);
        assert!(text.contains("lhd 0.0.1"), "{text}");
        assert!(!text.contains("lh service update"), "{text}");

        // A rebuild, modified after the copy.
        std::fs::write(&build, "#!/bin/sh\n# rebuilt\n").unwrap();
        let later = std::time::SystemTime::now() + Duration::from_secs(60);
        std::fs::File::options()
            .write(true)
            .open(&build)
            .unwrap()
            .set_modified(later)
            .unwrap();
        let r = binary_report(&e.ctx, &s, Some(&build)).unwrap();
        assert_eq!(r.newer_build.as_ref().map(|(p, _)| p), Some(&build));
        let text = binary_text(&r);
        assert!(text.contains("lh service update"), "{text}");
        assert!(text.contains(&build.display().to_string()), "{text}");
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
        let err = install(&e.ctx, None, &lh, false).unwrap_err().to_string();
        let searched = dir.canonicalize().unwrap().join("lhd");
        assert!(err.contains(&searched.display().to_string()), "{err}");
        assert!(err.contains("--lhd"), "{err}");
        assert!(!e.ctx.dir.exists(), "nothing written");
        assert!(!e.ctx.paths.logs.exists(), "nothing written");
        assert!(e.runner.calls().is_empty(), "{:?}", e.runner.calls());
        // An explicit --lhd that does not exist is named too.
        let bad = e.t.path().join("nope/lhd");
        let err = install(&e.ctx, Some(&bad), &lh, false)
            .unwrap_err()
            .to_string();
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
            let (def, _) = install(&e.ctx, None, &lh, false).unwrap();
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
        install(&e.ctx, None, &lh, false).unwrap();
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
