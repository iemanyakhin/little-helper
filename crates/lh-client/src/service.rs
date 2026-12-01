//! Installing the background service (spec: service-autostart), shared by `lh service install`
//! and the desktop app's "Start service" button.

use std::path::{Path, PathBuf};

use lh_platform::autostart::{self, ServiceConfig, ServiceManager};
use lh_platform::paths::{self, Paths};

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

/// Write the service definition for `lhd` and (re)start the service.
pub fn install(ctx: &Ctx, lhd: &Path) -> anyhow::Result<PathBuf> {
    let cfg = ServiceConfig {
        lhd: lhd.to_path_buf(),
        logs: ctx.paths.logs.clone(),
        home: ctx.home.clone(),
        log_level: "info".into(),
        lh_home: ctx.lh_home.clone(),
    };
    Ok(autostart::install(&ctx.dir, ctx.manager.as_ref(), &cfg)?)
}
