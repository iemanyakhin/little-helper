//! Installing the background service (spec: service-autostart), shared by `lh service install`
//! and the desktop app's "Start service" button.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use lh_platform::autostart::{self, ServiceConfig, ServiceManager};
use lh_platform::paths::{self, Os, Paths};
use lh_platform::signing::{self, BinaryInfo, Signature};

/// Reads version, signature and code hash of a binary ([`signing::describe`]; tests fake it).
pub type Probe = fn(Os, &Path) -> BinaryInfo;

/// Everything the service commands touch, passed in so tests use temp dirs and a fake manager.
pub struct Ctx {
    /// Directory of the service definition (`~/Library/LaunchAgents`, `~/.config/systemd/user`).
    pub dir: PathBuf,
    pub paths: Paths,
    pub home: PathBuf,
    pub lh_home: Option<PathBuf>,
    pub manager: Box<dyn ServiceManager>,
    /// How binaries are inspected (real: [`signing::describe`]).
    pub probe: Probe,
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
            probe: signing::describe,
        }
    }

    pub fn log_file(&self) -> PathBuf {
        self.paths.logs.join(autostart::LOG_FILE)
    }

    /// The pinned `lhd` the service runs ([`paths::service_binary`]).
    pub fn pinned_lhd(&self) -> PathBuf {
        paths::service_binary(&self.paths)
    }

    pub fn os(&self) -> Os {
        self.manager.os()
    }
}

pub fn is_executable(p: &Path) -> bool {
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

/// The first executable of `candidates` (canonical path), or an error naming all of them.
pub fn first_executable(candidates: &[PathBuf]) -> anyhow::Result<PathBuf> {
    for c in candidates {
        if is_executable(c) {
            return Ok(c.canonicalize()?);
        }
    }
    let list: Vec<String> = candidates.iter().map(|c| c.display().to_string()).collect();
    anyhow::bail!("lhd binary not found: searched {}", list.join(", "))
}

/// Result of copying a build to the pinned location.
#[derive(Debug, Clone)]
pub struct Pinned {
    /// The pinned path (`<data>/bin/lhd`).
    pub path: PathBuf,
    /// Where the copy came from.
    pub source: PathBuf,
    /// The copy that was there before, if any.
    pub old: Option<BinaryInfo>,
    pub new: BinaryInfo,
    /// Whether the pinned file changed (false: it already was this build).
    pub changed: bool,
}

impl Pinned {
    /// On macOS a changed binary has a new cdhash: the next Keychain read of each item asks once.
    pub fn keychain_warning(&self, os: Os) -> Option<String> {
        (self.changed && os == Os::Macos).then(|| {
            "note: macOS will ask once per Keychain item (telegram, provider keys) for the new lhd build; answer \"Always Allow\". Builds you make later do not change what the service runs until `lh service update`.".to_string()
        })
    }
}

/// On macOS refuse a source whose code hash changes on every build (ad-hoc from a plain
/// `cargo build`, or unsigned), unless `allow_unsigned`: every such build would cost one Keychain
/// approval per item. Linux has no such binding.
pub fn check_source(
    os: Os,
    source: &Path,
    info: &BinaryInfo,
    allow_unsigned: bool,
) -> anyhow::Result<()> {
    if os != Os::Macos || allow_unsigned {
        return Ok(());
    }
    let kind = match &info.signature {
        Some(Ok(Signature::Certificate { .. })) => return Ok(()),
        Some(Ok(Signature::AdHoc)) => "only ad-hoc signed (a plain `cargo build`)".to_string(),
        Some(Ok(Signature::Unsigned)) => "not signed".to_string(),
        Some(Err(e)) => format!("of unknown signature ({e})"),
        None => "of unknown signature".to_string(),
    };
    bail!(
        "refusing to install {}: it is {kind}, so macOS would ask for Keychain access again after every rebuild. Build a dev-signed lhd with `scripts/build-dev.sh` (once: `scripts/dev-cert.sh`), or pass --allow-unsigned",
        source.display()
    )
}

/// Whether two files have the same bytes.
pub fn same_contents(a: &Path, b: &Path) -> std::io::Result<bool> {
    use std::io::Read;
    if a.metadata()?.len() != b.metadata()?.len() {
        return Ok(false);
    }
    let (mut fa, mut fb) = (std::fs::File::open(a)?, std::fs::File::open(b)?);
    let (mut ba, mut bb) = (vec![0u8; 1 << 20], vec![0u8; 1 << 20]);
    loop {
        let n = fa.read(&mut ba)?;
        if n == 0 {
            return Ok(true);
        }
        fb.read_exact(&mut bb[..n])?;
        if ba[..n] != bb[..n] {
            return Ok(false);
        }
    }
}

/// Copy `source` to the pinned location (checked first, see [`check_source`]). The copy goes to a
/// temporary file and is renamed over the old one, so a running daemon keeps its (old) file.
/// Nothing is written when the check fails or the pinned file already has the same bytes.
pub fn pin(ctx: &Ctx, source: &Path, allow_unsigned: bool) -> anyhow::Result<Pinned> {
    let path = ctx.pinned_lhd();
    let os = ctx.os();
    let new = (ctx.probe)(os, source);
    let old = path.exists().then(|| (ctx.probe)(os, &path));
    let same_file = match (source.canonicalize(), path.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    if same_file {
        return Ok(Pinned {
            path,
            source: source.to_path_buf(),
            old,
            new,
            changed: false,
        });
    }
    check_source(os, source, &new, allow_unsigned)?;
    if path.exists() && same_contents(source, &path).unwrap_or(false) {
        return Ok(Pinned {
            path,
            source: source.to_path_buf(),
            old,
            new,
            changed: false,
        });
    }
    let dir = path.parent().context("pinned lhd has no directory")?;
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let tmp = dir.join(".lhd.new");
    std::fs::copy(source, &tmp)
        .with_context(|| format!("cannot copy {} to {}", source.display(), tmp.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
    }
    std::fs::rename(&tmp, &path).with_context(|| format!("cannot write {}", path.display()))?;
    Ok(Pinned {
        path,
        source: source.to_path_buf(),
        old,
        new,
        changed: true,
    })
}

fn config(ctx: &Ctx, lhd: &Path) -> ServiceConfig {
    ServiceConfig {
        lhd: lhd.to_path_buf(),
        logs: ctx.paths.logs.clone(),
        home: ctx.home.clone(),
        log_level: "info".into(),
        lh_home: ctx.lh_home.clone(),
    }
}

/// Pin `lhd` ([`pin`]), write the service definition for the pinned copy and (re)start the
/// service. Returns the definition path and the pin result. Nothing is written when the source
/// is refused.
pub fn install(ctx: &Ctx, lhd: &Path, allow_unsigned: bool) -> anyhow::Result<(PathBuf, Pinned)> {
    let pinned = pin(ctx, lhd, allow_unsigned)?;
    let def = autostart::install(&ctx.dir, ctx.manager.as_ref(), &config(ctx, &pinned.path))?;
    Ok((def, pinned))
}

/// Replace the pinned copy with `lhd` and restart the service, only when the build differs.
/// The service must be installed. A definition that still runs another path is rewritten to
/// the pinned copy.
pub fn update(ctx: &Ctx, lhd: &Path, allow_unsigned: bool) -> anyhow::Result<Pinned> {
    let s = autostart::status(&ctx.dir, ctx.manager.as_ref())?;
    if !s.installed {
        bail!("service is not installed. Install it with: lh service install");
    }
    let pinned = pin(ctx, lhd, allow_unsigned)?;
    if s.program.as_deref() != Some(pinned.path.as_path()) {
        autostart::install(&ctx.dir, ctx.manager.as_ref(), &config(ctx, &pinned.path))?;
    } else if pinned.changed {
        if s.state == autostart::State::NotLoaded {
            ctx.manager.load(&s.definition)?;
        } else {
            ctx.manager.restart()?;
        }
    }
    Ok(pinned)
}
