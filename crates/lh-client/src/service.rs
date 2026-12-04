//! Installing the background service (spec: service-autostart), shared by `lh service install`
//! and the desktop app's "Start service" button.

use std::path::{Path, PathBuf};

use anyhow::{Context, bail};
use lh_platform::autostart::{self, ServiceConfig, ServiceManager};
use lh_platform::paths::{self, Os, Paths};
use lh_platform::signing::{self, BinaryInfo, DevSigner, Signature};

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
    /// The source was ad-hoc signed or unsigned and the copy was signed with the dev identity
    /// (the source itself is not modified).
    pub signed: bool,
    /// The program the service definition ran before, when it was another path (filled by
    /// [`install_with`] / [`update_with`]; change fix-calendar-access).
    pub moved_from: Option<PathBuf>,
}

impl Pinned {
    /// macOS keys privacy permissions (calendars, microphone) of a bare executable such as
    /// `lhd` by its path: a service that now runs another path is a new client and has to be
    /// allowed once again (change fix-calendar-access).
    pub fn permission_note(&self, os: Os) -> Option<String> {
        let from = self.moved_from.as_ref().filter(|_| os == Os::Macos)?;
        Some(format!(
            "note: the service binary moved from {} to {}. macOS grants calendar and microphone access per binary path, so the new path has none yet, even if System Settings still shows lhd as allowed (that entry is the old path). Grant it once: `lh calendar connect eventkit` (calendars; allow in the dialog) and the first dictation (microphone).",
            from.display(),
            self.path.display()
        ))
    }

    /// On macOS a changed binary has a new cdhash: the next Keychain read of each item asks once.
    pub fn keychain_warning(&self, os: Os) -> Option<String> {
        (self.changed && os == Os::Macos).then(|| {
            "note: macOS will ask once (a Keychain dialog) for the new lhd build to read the Little Helper secret vault (on the first start after an upgrade also once per old per-secret item, which is then migrated into the vault); answer \"Always Allow\". Builds you make later do not change what the service runs until `lh service update`.".to_string()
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
        "refusing to install {}: it is {kind}, so macOS would ask for Keychain access again after every rebuild. Create the «Little Helper Dev» identity once with `scripts/dev-cert.sh` and run the command again (`lh` then signs its copy), or build with `scripts/build-dev.sh`, or pass --allow-unsigned",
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

/// Signs a copy of an ad-hoc/unsigned `lhd` in place (macOS: the dev identity, see
/// `lh_platform::signing::DevSigner`). Fails when it cannot (e.g. no identity).
pub type Signer<'a> = &'a dyn Fn(&Path) -> anyhow::Result<()>;

/// Code-signing identifier of `lhd` (as in `scripts/dev-sign.sh`).
pub const LHD_IDENTIFIER: &str = "dev.littlehelper.lhd";

/// How `lh service install|update` and the app sign the pinned copy of an ad-hoc/unsigned `lhd`
/// (like `scripts/dev-sign.sh`).
pub fn sign_fn(signer: &DevSigner) -> impl Fn(&Path) -> anyhow::Result<()> + '_ {
    move |p: &Path| {
        signer
            .sign(
                p,
                LHD_IDENTIFIER,
                Some(lh_platform::signing::LHD_ENTITLEMENTS),
            )
            .map_err(anyhow::Error::msg)
    }
}

/// The signer of `lh service install|update` and the app: the system one on macOS unless
/// `allow_unsigned` (then nothing needs signing), none elsewhere.
pub fn system_signer(os: Os, allow_unsigned: bool) -> Option<DevSigner> {
    (os == Os::Macos && !allow_unsigned).then(DevSigner::system)
}

/// Copy `source` to the pinned location (checked first, see [`check_source`]). The copy goes to a
/// temporary file and is renamed over the old one, so a running daemon keeps its (old) file.
/// Nothing is written when the check fails or the pinned file already has the same bytes.
pub fn pin(ctx: &Ctx, source: &Path, allow_unsigned: bool) -> anyhow::Result<Pinned> {
    pin_with(ctx, source, allow_unsigned, None)
}

/// [`pin`], but a source that [`check_source`] refuses is signed with `signer` instead (on a
/// temporary copy, so the build output stays as it is). Refused as before when there is no
/// signer or signing fails; then nothing is written.
pub fn pin_with(
    ctx: &Ctx,
    source: &Path,
    allow_unsigned: bool,
    signer: Option<Signer<'_>>,
) -> anyhow::Result<Pinned> {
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
            signed: false,
            moved_from: None,
        });
    }
    if let Err(refused) = check_source(os, source, &new, allow_unsigned) {
        return match signer {
            Some(sign) => pin_signed(ctx, source, path, old, sign, refused),
            None => Err(refused),
        };
    }
    if path.exists() && same_contents(source, &path).unwrap_or(false) {
        return Ok(Pinned {
            path,
            source: source.to_path_buf(),
            old,
            new,
            changed: false,
            signed: false,
            moved_from: None,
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
        signed: false,
        moved_from: None,
    })
}

/// Copy `source` to a temporary file next to the pinned path, sign it and rename it over the
/// pinned copy, unless the signed copy has the code hash of the pinned one (then nothing changes).
fn pin_signed(
    ctx: &Ctx,
    source: &Path,
    path: PathBuf,
    old: Option<BinaryInfo>,
    sign: Signer<'_>,
    refused: anyhow::Error,
) -> anyhow::Result<Pinned> {
    let os = ctx.os();
    let dir = path.parent().context("pinned lhd has no directory")?;
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    let tmp = dir.join(".lhd.new");
    let cleanup = |e: anyhow::Error| {
        let _ = std::fs::remove_file(&tmp);
        e
    };
    std::fs::copy(source, &tmp)
        .with_context(|| format!("cannot copy {} to {}", source.display(), tmp.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| cleanup(e.into()))?;
    }
    if let Err(e) = sign(&tmp) {
        return Err(cleanup(anyhow::anyhow!(
            "{refused:#}\nsigning a copy with the dev identity failed: {e:#}"
        )));
    }
    let new = (ctx.probe)(os, &tmp);
    check_source(os, &tmp, &new, false).map_err(cleanup)?;
    let same = old
        .as_ref()
        .and_then(|o| o.code_hash.as_ref())
        .is_some_and(|h| new.code_hash.as_ref() == Some(h));
    if same {
        let _ = std::fs::remove_file(&tmp);
    } else {
        std::fs::rename(&tmp, &path)
            .with_context(|| format!("cannot write {}", path.display()))
            .map_err(cleanup)?;
    }
    Ok(Pinned {
        path,
        source: source.to_path_buf(),
        old,
        new,
        changed: !same,
        signed: true,
        moved_from: None,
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
    install_with(ctx, lhd, allow_unsigned, None)
}

/// [`install`] that signs an ad-hoc/unsigned source with `signer` ([`pin_with`]).
pub fn install_with(
    ctx: &Ctx,
    lhd: &Path,
    allow_unsigned: bool,
    signer: Option<Signer<'_>>,
) -> anyhow::Result<(PathBuf, Pinned)> {
    let before = autostart::status(&ctx.dir, ctx.manager.as_ref())
        .ok()
        .filter(|s| s.installed)
        .and_then(|s| s.program);
    let mut pinned = pin_with(ctx, lhd, allow_unsigned, signer)?;
    pinned.moved_from = before.filter(|p| *p != pinned.path);
    let def = autostart::install(&ctx.dir, ctx.manager.as_ref(), &config(ctx, &pinned.path))?;
    Ok((def, pinned))
}

/// Replace the pinned copy with `lhd` and restart the service, only when the build differs.
/// The service must be installed. A definition that still runs another path is rewritten to
/// the pinned copy.
pub fn update(ctx: &Ctx, lhd: &Path, allow_unsigned: bool) -> anyhow::Result<Pinned> {
    update_with(ctx, lhd, allow_unsigned, None)
}

/// [`update`] that signs an ad-hoc/unsigned source with `signer` ([`pin_with`]).
pub fn update_with(
    ctx: &Ctx,
    lhd: &Path,
    allow_unsigned: bool,
    signer: Option<Signer<'_>>,
) -> anyhow::Result<Pinned> {
    let s = autostart::status(&ctx.dir, ctx.manager.as_ref())?;
    if !s.installed {
        bail!("service is not installed. Install it with: lh service install");
    }
    let mut pinned = pin_with(ctx, lhd, allow_unsigned, signer)?;
    if s.program.as_deref() != Some(pinned.path.as_path()) {
        pinned.moved_from = s.program.clone();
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
