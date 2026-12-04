//! `lh doctor`: independent environment checks run concurrently.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use lh_proto::{Check, CheckStatus, DoctorReport};

fn check(id: &str, status: CheckStatus, message: impl Into<String>) -> Check {
    Check {
        id: id.into(),
        status,
        message: message.into(),
    }
}

pub async fn run(daemon: &str, json: bool) -> ExitCode {
    let ollama = std::env::var("LH_OLLAMA_URL").unwrap_or_else(|_| "http://127.0.0.1:11434".into());
    let (model, daemon_check, vault, calendar) = tokio::join!(
        local_model(&ollama),
        daemon_reachable(daemon),
        secret_vault(daemon),
        calendar_access(daemon)
    );
    let ctx = crate::service::Ctx::system();
    let service_status = crate::service::status(&ctx);
    let binary = service_status.as_ref().ok().and_then(|s| {
        let exe = std::env::current_exe().ok();
        let candidate = exe.and_then(|e| crate::service::find_lhd(None, &e).ok());
        crate::service::binary_report(&ctx, s, candidate.as_deref())
    });
    let report = DoctorReport::new(vec![
        os(),
        data_dir(),
        git(),
        model,
        office(),
        sandbox(),
        daemon_check,
        service_check(service_status.as_ref(), binary.as_ref()),
        signing(service_status.as_ref().ok()),
        vault,
        calendar,
    ]);
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).expect("serialize report")
        );
    } else {
        for c in &report.checks {
            let tag = match c.status {
                CheckStatus::Ok => "ok  ",
                CheckStatus::Warn => "warn",
                CheckStatus::Fail => "FAIL",
            };
            println!("[{tag}] {:<12} {}", c.id, c.message);
        }
    }
    if report.ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn os() -> Check {
    check(
        "os",
        CheckStatus::Ok,
        format!("{} {}", lh_core::os_name(), std::env::consts::ARCH),
    )
}

fn data_dir() -> Check {
    let paths = lh_platform::paths::current();
    match lh_platform::paths::ensure_dir(&paths.data) {
        Ok(()) => check(
            "data_dir",
            CheckStatus::Ok,
            paths.data.display().to_string(),
        ),
        Err(e) => check("data_dir", CheckStatus::Fail, e.to_string()),
    }
}

/// Find an executable on PATH.
fn which(name: &str) -> Option<PathBuf> {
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

fn git() -> Check {
    match which("git") {
        Some(p) => check("git", CheckStatus::Ok, p.display().to_string()),
        None => check(
            "git",
            CheckStatus::Fail,
            "git not found on PATH; install git",
        ),
    }
}

fn office() -> Check {
    let mac_app = PathBuf::from("/Applications/LibreOffice.app/Contents/MacOS/soffice");
    let found = which("soffice").or_else(|| is_executable(&mac_app).then_some(mac_app));
    match found {
        Some(p) => check(
            "office",
            CheckStatus::Ok,
            format!("LibreOffice: {}", p.display()),
        ),
        None => check(
            "office",
            CheckStatus::Warn,
            "LibreOffice (soffice) not found; office previews will be unavailable",
        ),
    }
}

/// OS sandbox for `shell_run` (spec: platform-sandbox, "Availability probe").
fn sandbox() -> Check {
    match lh_platform::sandbox::probe() {
        Ok(m) => check("sandbox", CheckStatus::Ok, m.name()),
        Err(e) => check("sandbox", CheckStatus::Warn, e.message),
    }
}

#[derive(serde::Deserialize)]
struct Tags {
    models: Vec<Model>,
}

#[derive(serde::Deserialize)]
struct Model {
    name: String,
}

async fn local_model(base: &str) -> Check {
    let url = format!("{}/api/tags", base.trim_end_matches('/'));
    let res = async {
        crate::http()
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .json::<Tags>()
            .await
    };
    match res.await {
        Ok(t) if t.models.is_empty() => check(
            "local_model",
            CheckStatus::Warn,
            format!("{base} reachable but no models installed (e.g. `ollama pull qwen3.5:4b`)"),
        ),
        Ok(t) => {
            let names: Vec<_> = t.models.into_iter().map(|m| m.name).collect();
            check(
                "local_model",
                CheckStatus::Ok,
                format!("{base}: {}", names.join(", ")),
            )
        }
        Err(_) => check(
            "local_model",
            CheckStatus::Warn,
            format!("no local model server at {base}; start Ollama (`ollama serve`)"),
        ),
    }
}

/// The vault state as the daemon sees it. `lh` never reads the OS store itself here (on macOS
/// that would cost a Keychain dialog for the `lh` build).
async fn secret_vault(base: &str) -> Check {
    let d = lh_client::Daemon::from_env(base);
    if !d.has_token() {
        return vault_check(Err("the daemon has not run in this data directory"));
    }
    match tokio::time::timeout(std::time::Duration::from_secs(2), d.secret_store()).await {
        Ok(Ok(info)) => vault_check(Ok(&info)),
        Ok(Err(lh_client::Error::Api(e))) if lh_proto::compat::is_unknown_route(&e) => vault_check(
            Err("the running lhd predates the secret vault; update it with `lh service update`"),
        ),
        Ok(Err(lh_client::Error::Api(e))) => vault_check(Err(&e.error.message)),
        Ok(Err(_)) | Err(_) => vault_check(Err("the daemon is not running")),
    }
}

/// spec: cli-doctor, "Doctor secret vault check".
pub(crate) fn vault_check(info: Result<&lh_proto::secrets::SecretStoreInfo, &str>) -> Check {
    use lh_platform::secrets::{SERVICE, vault::VAULT_ACCOUNT};
    const ID: &str = "secrets";
    let info = match info {
        Ok(i) => i,
        Err(why) => {
            return check(ID, CheckStatus::Ok, format!("vault state unknown: {why}"));
        }
    };
    let Some(v) = &info.vault else {
        return check(
            ID,
            CheckStatus::Ok,
            format!("{} store (no vault; test setup)", info.store),
        );
    };
    if let Some(e) = &v.error {
        return check(
            ID,
            CheckStatus::Warn,
            format!("cannot read the secret vault: {e}"),
        );
    }
    if !v.loaded {
        return check(
            ID,
            CheckStatus::Ok,
            "the daemon has not read the secret vault yet (it does at start)",
        );
    }
    let migrated = if v.migrated.is_empty() {
        "no old per-secret items migrated".to_string()
    } else {
        format!(
            "migrated from old per-secret items: {}",
            v.migrated.join(", ")
        )
    };
    let place = format!("one item `{SERVICE}`/`{VAULT_ACCOUNT}`");
    let base = if v.exists {
        format!(
            "{} secrets in {place} (format v{}); {migrated}",
            v.items, v.version
        )
    } else {
        format!("vault {place} not created yet (no secrets stored)")
    };
    if v.legacy_left.is_empty() {
        check(ID, CheckStatus::Ok, base)
    } else {
        check(
            ID,
            CheckStatus::Warn,
            format!(
                "{base}; old items still present: {} (copied into the vault; the daemon deletes them at its next start, or delete them in Keychain Access)",
                v.legacy_left.join(", ")
            ),
        )
    }
}

/// The calendar permission as the daemon sees it (`lh` itself never asks EventKit: its own
/// permission would be a different TCC client; change fix-calendar-access).
async fn calendar_access(base: &str) -> Check {
    let d = lh_client::Daemon::from_env(base);
    if !d.has_token() {
        return calendar_check(Err("the daemon has not run in this data directory"));
    }
    match tokio::time::timeout(std::time::Duration::from_secs(25), d.calendar_access()).await {
        Ok(Ok(a)) => calendar_check(Ok(&a)),
        Ok(Err(lh_client::Error::Api(e))) if lh_proto::compat::is_unknown_route(&e) => {
            calendar_check(Err(
                "the running lhd predates this check; update it with `lh service update`",
            ))
        }
        Ok(Err(lh_client::Error::Api(e))) => calendar_check(Err(&e.error.message)),
        Ok(Err(_)) | Err(_) => calendar_check(Err("the daemon is not running")),
    }
}

/// spec: cli-doctor, "Doctor shows calendar access" (change fix-calendar-access).
pub(crate) fn calendar_check(a: Result<&lh_proto::calendar::CalendarAccess, &str>) -> Check {
    const ID: &str = "calendar";
    let a = match a {
        Ok(a) => a,
        Err(why) => {
            return check(
                ID,
                CheckStatus::Ok,
                format!("calendar access unknown: {why}"),
            );
        }
    };
    if !a.supported {
        return check(
            ID,
            CheckStatus::Ok,
            "no system calendar store here (CalDAV only)",
        );
    }
    match (a.access.as_str(), a.eventkit_connected) {
        ("full_access", true) => check(
            ID,
            CheckStatus::Ok,
            "lhd has full access to the macOS calendars; connected",
        ),
        ("full_access", false) => check(
            ID,
            CheckStatus::Ok,
            "lhd has full access to the macOS calendars; not connected (lh calendar connect eventkit)",
        ),
        (_, true) => check(
            ID,
            CheckStatus::Warn,
            format!("macOS calendars connected, but {}", a.hint),
        ),
        (access, false) => check(
            ID,
            CheckStatus::Ok,
            format!("macOS calendars not connected (lhd access: {access})"),
        ),
    }
}

async fn daemon_reachable(base: &str) -> Check {
    daemon_check(base, crate::fetch_health(base).await.ok().as_ref())
}

/// The daemon check, with the feature diff against this build (spec: cli-doctor, "Doctor warns
/// about an outdated service").
pub(crate) fn daemon_check(base: &str, health: Option<&lh_proto::Health>) -> Check {
    use lh_proto::compat::{Compat, UPDATE_COMMAND};
    let Some(h) = health else {
        return check(
            "daemon",
            CheckStatus::Warn,
            format!("lhd not running at {base}"),
        );
    };
    let c = Compat::check(h);
    if !c.outdated() {
        return check(
            "daemon",
            CheckStatus::Ok,
            format!("lhd {} at {base}", h.version),
        );
    }
    let missing = if c.missing.is_empty() {
        String::new()
    } else {
        format!("; missing features: {}", c.missing.join(", "))
    };
    check(
        "daemon",
        CheckStatus::Warn,
        format!(
            "lhd {} at {base} is older than this lh (api {}, this build {}){missing}; update the service with `{UPDATE_COMMAND}`",
            h.version,
            h.api,
            lh_proto::API_VERSION
        ),
    )
}

/// spec: service-autostart, "Doctor service check".
pub(crate) fn service_check(
    status: Result<&lh_platform::autostart::Status, &anyhow::Error>,
    binary: Option<&crate::service::BinaryReport>,
) -> Check {
    use lh_platform::autostart::State;
    match status {
        Ok(s) if !s.installed => check(
            "service",
            CheckStatus::Warn,
            "not installed; run `lh service install` to start lhd at login",
        ),
        Ok(s) => match s.state {
            State::Running { .. } => {
                let mut msg = format!(
                    "{} ({})",
                    crate::service::state_text(s.state),
                    s.program
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default()
                );
                let mut status = CheckStatus::Ok;
                if let Some(b) = binary {
                    msg.push_str(&format!(", {}", b.info.summary()));
                    if !b.pinned {
                        status = CheckStatus::Warn;
                        msg.push_str("; runs a build path, not a pinned copy, so every rebuild changes what runs: pin it with `lh service install`");
                    }
                    if let Some((p, info)) = &b.newer_build {
                        msg.push_str(&format!(
                            "; newer build {} ({}): switch with `lh service update`",
                            p.display(),
                            info.summary()
                        ));
                    }
                }
                check("service", status, msg)
            }
            st => check(
                "service",
                CheckStatus::Warn,
                format!(
                    "installed but {}; run `lh service restart` (see `lh service logs`)",
                    crate::service::state_text(st)
                ),
            ),
        },
        Err(e) => check("service", CheckStatus::Warn, format!("cannot query: {e:#}")),
    }
}

/// spec: dev-signing, "Doctor signing check". Inspects the `lhd` the service runs, else the one
/// next to `lh`.
fn signing(service: Option<&lh_platform::autostart::Status>) -> Check {
    use lh_platform::paths::Os;
    let os = Os::current();
    if os != Os::Macos {
        return signing_check(os, None, false);
    }
    let installed = service.is_some_and(|s| s.installed);
    let lhd = service.and_then(|s| s.program.clone()).or_else(|| {
        let exe = std::env::current_exe().ok()?;
        crate::service::find_lhd(None, &exe).ok()
    });
    let inspected = lhd
        .as_deref()
        .map(|p| (p, lh_platform::signing::inspect(p)));
    signing_check(os, inspected, installed)
}

pub(crate) fn signing_check(
    os: lh_platform::paths::Os,
    lhd: Option<(&Path, Result<lh_platform::signing::Signature, String>)>,
    service_installed: bool,
) -> Check {
    use lh_platform::signing::Signature;
    // `lh service update` signs the pinned copy of any build, including a plain `cargo build`
    // (change keychain-single-item-vault), so the hint no longer asks for build-dev.sh.
    const FIX: &str = "run `lh service update`: it signs the service's copy of lhd with the «Little Helper Dev» identity (create it once with `scripts/dev-cert.sh`)";
    if os != lh_platform::paths::Os::Macos {
        return check(
            "signing",
            CheckStatus::Ok,
            "not applicable (the Linux secret store does not bind access to binaries)",
        );
    }
    let Some((path, sig)) = lhd else {
        return check(
            "signing",
            CheckStatus::Ok,
            "lhd not found next to lh; nothing to check",
        );
    };
    let p = path.display();
    match sig {
        Ok(Signature::Certificate { identifier }) => check(
            "signing",
            CheckStatus::Ok,
            format!("lhd signed as {identifier} ({p})"),
        ),
        Ok(s) => {
            let kind = if s == Signature::Unsigned {
                "unsigned"
            } else {
                "only ad-hoc signed"
            };
            if service_installed {
                check(
                    "signing",
                    CheckStatus::Warn,
                    format!(
                        "lhd ({p}) is {kind} and runs as a service: after each rebuild macOS asks again for Keychain access and requests wait for the dialog; {FIX}"
                    ),
                )
            } else {
                check(
                    "signing",
                    CheckStatus::Ok,
                    format!(
                        "lhd ({p}) is {kind}; fine without the service, `lh service install` signs its copy (once: `scripts/dev-cert.sh`)"
                    ),
                )
            }
        }
        Err(e) if service_installed => check(
            "signing",
            CheckStatus::Warn,
            format!("cannot check the signature of lhd: {e}"),
        ),
        Err(e) => check(
            "signing",
            CheckStatus::Ok,
            format!("cannot check the signature of lhd ({e}); not needed without the service"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lh_platform::autostart::{State, Status};

    fn status(installed: bool, state: State) -> Status {
        Status {
            definition: "/x/dev.littlehelper.lhd.plist".into(),
            installed,
            program: installed.then(|| "/x/lhd".into()),
            state,
        }
    }

    /// cli-doctor "Doctor shows calendar access" (fix-calendar-access).
    #[test]
    fn doctor_shows_calendar_access() {
        use lh_platform::calendar::{Access, access_hint};
        let a = |access: Access, connected: bool| lh_proto::calendar::CalendarAccess {
            supported: true,
            access: access.as_str().into(),
            eventkit_connected: connected,
            hint: access_hint(access),
        };
        let c = calendar_check(Ok(&a(Access::NotDetermined, true)));
        assert_eq!((c.id.as_str(), c.status), ("calendar", CheckStatus::Warn));
        assert!(c.message.contains("not_determined"), "{}", c.message);
        assert!(
            c.message.contains("lh calendar connect eventkit"),
            "{}",
            c.message
        );
        let c = calendar_check(Ok(&a(Access::Denied, true)));
        assert_eq!(c.status, CheckStatus::Warn);
        assert!(c.message.contains("Privacy & Security"), "{}", c.message);
        let c = calendar_check(Ok(&a(Access::FullAccess, true)));
        assert_eq!(c.status, CheckStatus::Ok);
        assert!(c.message.contains("full access"), "{}", c.message);
        // nothing connected: no warning
        assert_eq!(
            calendar_check(Ok(&a(Access::NotDetermined, false))).status,
            CheckStatus::Ok
        );
        assert_eq!(
            calendar_check(Err("the daemon is not running")).status,
            CheckStatus::Ok
        );
    }

    /// cli-doctor "Doctor shows the secret vault".
    #[test]
    fn doctor_shows_the_secret_vault() {
        use lh_proto::secrets::{SecretStoreInfo, VaultInfo};
        let info = |v: VaultInfo| SecretStoreInfo {
            store: "os".into(),
            vault: Some(v),
        };
        let migrated = info(VaultInfo {
            loaded: true,
            exists: true,
            version: 1,
            items: 3,
            migrated: vec!["chatgpt:app".into(), "openrouter".into(), "telegram".into()],
            ..Default::default()
        });
        let c = vault_check(Ok(&migrated));
        assert_eq!((c.id.as_str(), c.status), ("secrets", CheckStatus::Ok));
        assert!(
            c.message
                .contains("3 secrets in one item `little-helper`/`vault`")
                && c.message.contains(
                    "migrated from old per-secret items: chatgpt:app, openrouter, telegram"
                ),
            "{}",
            c.message
        );
        let fresh = info(VaultInfo {
            loaded: true,
            exists: true,
            version: 1,
            items: 1,
            ..Default::default()
        });
        assert!(
            vault_check(Ok(&fresh))
                .message
                .contains("no old per-secret items migrated")
        );
        let left = info(VaultInfo {
            loaded: true,
            exists: true,
            version: 1,
            items: 1,
            migrated: vec!["telegram".into()],
            legacy_left: vec!["telegram".into()],
            ..Default::default()
        });
        let c = vault_check(Ok(&left));
        assert_eq!(c.status, CheckStatus::Warn);
        assert!(
            c.message.contains("old items still present: telegram"),
            "{}",
            c.message
        );
        let failed = info(VaultInfo {
            error: Some("the secret store did not answer within 30 s".into()),
            ..Default::default()
        });
        assert_eq!(vault_check(Ok(&failed)).status, CheckStatus::Warn);
        let c = vault_check(Err("the daemon is not running"));
        assert_eq!(c.status, CheckStatus::Ok);
        assert!(c.message.contains("unknown"), "{}", c.message);
        let mem = SecretStoreInfo {
            store: "memory".into(),
            vault: None,
        };
        assert!(vault_check(Ok(&mem)).message.contains("no vault"));
    }

    /// service-autostart "Doctor without service" (check logic; `doctor --json` itself is
    /// covered in tests/cli.rs).
    #[test]
    fn doctor_without_service() {
        let c = service_check(Ok(&status(false, State::NotLoaded)), None);
        assert_eq!((c.id.as_str(), c.status), ("service", CheckStatus::Warn));
        assert!(c.message.contains("lh service install"), "{}", c.message);
    }

    #[test]
    fn doctor_service_states() {
        let c = service_check(Ok(&status(true, State::Running { pid: Some(7) })), None);
        assert_eq!(c.status, CheckStatus::Ok);
        assert!(c.message.contains("pid 7") && c.message.contains("/x/lhd"));
        let c = service_check(Ok(&status(true, State::Stopped)), None);
        assert_eq!(c.status, CheckStatus::Warn);
        assert!(c.message.contains("lh service restart"), "{}", c.message);
    }

    /// service-autostart "Doctor shows the service binary": the build, an unpinned path (warn)
    /// and a newer build with the `lh service update` hint.
    #[test]
    fn doctor_shows_the_service_binary() {
        use crate::service::BinaryReport;
        use lh_platform::signing::BinaryInfo;
        let info = |h: &str| BinaryInfo {
            version: Some("lhd 0.0.1".into()),
            signature: None,
            code_hash: Some(format!("cdhash:{h}")),
        };
        let running = status(true, State::Running { pid: Some(7) });
        let pinned = BinaryReport {
            program: "/x/lhd".into(),
            pinned: true,
            info: info("aaaa"),
            newer_build: None,
        };
        let c = service_check(Ok(&running), Some(&pinned));
        assert_eq!(c.status, CheckStatus::Ok, "{}", c.message);
        assert!(
            c.message.contains("lhd 0.0.1, cdhash:aaaa"),
            "{}",
            c.message
        );
        let newer = BinaryReport {
            newer_build: Some(("/src/target/debug/lhd".into(), info("bbbb"))),
            ..pinned.clone()
        };
        let c = service_check(Ok(&running), Some(&newer));
        assert_eq!(c.status, CheckStatus::Ok, "{}", c.message);
        assert!(
            c.message.contains("/src/target/debug/lhd") && c.message.contains("lh service update"),
            "{}",
            c.message
        );
        let unpinned = BinaryReport {
            pinned: false,
            ..pinned
        };
        let c = service_check(Ok(&running), Some(&unpinned));
        assert_eq!(c.status, CheckStatus::Warn);
        assert!(c.message.contains("lh service install"), "{}", c.message);
    }

    fn health(api: u32, features: &[&str]) -> lh_proto::Health {
        lh_proto::Health {
            status: "ok".into(),
            version: "0.1.0".into(),
            api,
            os: "macos".into(),
            uptime_s: 1,
            features: features.iter().map(|s| s.to_string()).collect(),
        }
    }

    /// cli-doctor "Doctor warns about an outdated service": the missing features and the
    /// `lh service update` hint; a current daemon is ok.
    #[test]
    fn doctor_warns_about_an_outdated_service() {
        use lh_proto::compat::{FEATURES, GOALS, WORKSPACES};
        let base = "http://127.0.0.1:38470";
        let c = daemon_check(base, Some(&health(lh_proto::API_VERSION, FEATURES)));
        assert_eq!(c.status, CheckStatus::Ok, "{}", c.message);
        let have: Vec<&str> = FEATURES
            .iter()
            .copied()
            .filter(|f| *f != GOALS && *f != WORKSPACES)
            .collect();
        let c = daemon_check(base, Some(&health(lh_proto::API_VERSION, &have)));
        assert_eq!(c.status, CheckStatus::Warn);
        assert!(
            c.message.contains("missing features: goals, workspaces")
                && c.message.contains("lh service update"),
            "{}",
            c.message
        );
        // an api 1 daemon lists no features at all
        let c = daemon_check(base, Some(&health(1, &[])));
        assert_eq!(c.status, CheckStatus::Warn);
        assert!(c.message.contains("api 1") && c.message.contains(WORKSPACES));
        let c = daemon_check(base, None);
        assert!(c.message.contains("not running"));
    }

    /// dev-signing "Ad-hoc daemon as a service" (check logic with fake codesign output; the
    /// `lh doctor --json` path is covered in tests/cli.rs).
    #[test]
    fn signing_check_states() {
        use lh_platform::paths::Os;
        use lh_platform::signing::parse_codesign_display;
        let lhd = Path::new("/x/lhd");
        let adhoc = || Ok(parse_codesign_display("Identifier=lhd\nSignature=adhoc\n"));
        let c = signing_check(Os::Macos, Some((lhd, adhoc())), true);
        assert_eq!((c.id.as_str(), c.status), ("signing", CheckStatus::Warn));
        assert!(c.message.contains("lh service update"), "{}", c.message);
        assert!(c.message.contains("scripts/dev-cert.sh"), "{}", c.message);
        let c = signing_check(Os::Macos, Some((lhd, adhoc())), false);
        assert_eq!(c.status, CheckStatus::Ok, "{}", c.message);
        assert!(c.message.contains("ad-hoc"), "{}", c.message);
        let signed =
            parse_codesign_display("Identifier=dev.littlehelper.lhd\nSignature size=1683\n");
        let c = signing_check(Os::Macos, Some((lhd, Ok(signed))), true);
        assert_eq!(c.status, CheckStatus::Ok);
        assert!(c.message.contains("dev.littlehelper.lhd"), "{}", c.message);
        let c = signing_check(Os::Linux, None, true);
        assert_eq!(c.status, CheckStatus::Ok);
        assert!(c.message.contains("not applicable"), "{}", c.message);
        let c = signing_check(Os::Macos, Some((lhd, Err("boom".into()))), true);
        assert_eq!(c.status, CheckStatus::Warn);
    }
}
