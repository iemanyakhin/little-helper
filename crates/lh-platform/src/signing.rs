//! Code signatures of our binaries on macOS (spec: dev-signing, "Doctor signing check").
//!
//! The Keychain trusts a program by its designated requirement. An ad-hoc signature (what
//! `cargo build` produces on Apple Silicon) pins the binary's hash, so each rebuild looks like a
//! new program; a certificate signature (`scripts/dev-sign.sh`) stays the same across rebuilds.

use std::path::Path;

use crate::paths::Os;

/// What kind of signature a binary has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signature {
    Unsigned,
    /// Ad-hoc (no certificate), e.g. the linker signature of a `cargo build` on Apple Silicon.
    AdHoc,
    /// Signed with a certificate under this identifier (e.g. `dev.littlehelper.lhd`).
    Certificate {
        identifier: String,
    },
}

impl Signature {
    /// Whether the signature changes with every rebuild (Keychain approvals do not survive).
    pub fn changes_on_rebuild(&self) -> bool {
        !matches!(self, Signature::Certificate { .. })
    }
}

/// Parse the output (stderr) of `codesign -d -v <path>`.
pub fn parse_codesign_display(output: &str) -> Signature {
    if output.contains("not signed at all") {
        return Signature::Unsigned;
    }
    let adhoc = output.lines().any(|l| {
        let l = l.trim();
        l == "Signature=adhoc" || (l.starts_with("CodeDirectory") && l.contains("adhoc"))
    });
    if adhoc {
        return Signature::AdHoc;
    }
    let identifier = output
        .lines()
        .find_map(|l| l.trim().strip_prefix("Identifier="))
        .unwrap_or_default()
        .to_string();
    Signature::Certificate { identifier }
}

/// The code directory hash from `codesign -d -vvv` output (`CDHash=<hex>`): what a macOS
/// Keychain partition list records for code without a Team ID (`cdhash:<hex>`).
pub fn parse_cdhash(output: &str) -> Option<String> {
    output
        .lines()
        .find_map(|l| l.trim().strip_prefix("CDHash="))
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
}

/// Run `/usr/bin/codesign -d -vvv` on `path`: the signature kind and the cdhash (macOS only).
pub fn inspect_full(path: &Path) -> Result<(Signature, Option<String>), String> {
    let out = std::process::Command::new("/usr/bin/codesign")
        .args(["-d", "-vvv"])
        .arg(path)
        .output()
        .map_err(|e| format!("cannot run codesign: {e}"))?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let sig = parse_codesign_display(&text);
    if !out.status.success() && sig != Signature::Unsigned {
        return Err(format!(
            "codesign failed for {}: {}",
            path.display(),
            text.trim()
        ));
    }
    Ok((sig, parse_cdhash(&text)))
}

/// Run `/usr/bin/codesign -d -vvv` on `path` and parse the signature kind (macOS only).
pub fn inspect(path: &Path) -> Result<Signature, String> {
    inspect_full(path).map(|(s, _)| s)
}

/// What `lh service install|update|status` shows about an `lhd` binary
/// (spec: service-autostart, "Pinned service binary").
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BinaryInfo {
    /// First line of `<binary> --version`, e.g. `lhd 0.0.1`.
    pub version: Option<String>,
    /// macOS only: the signature kind, or why it could not be read. `None` on Linux.
    pub signature: Option<Result<Signature, String>>,
    /// `cdhash:<hex>` on macOS (what the Keychain partition list records), else
    /// `content:<hex>` (a hash of the file bytes; identifies a build, not cryptographic).
    pub code_hash: Option<String>,
}

impl BinaryInfo {
    /// `lhd 0.0.1, cdhash:5249…` (or `unknown version`).
    pub fn summary(&self) -> String {
        format!(
            "{}, {}",
            self.version.as_deref().unwrap_or("unknown version"),
            self.code_hash.as_deref().unwrap_or("unknown code hash")
        )
    }
}

/// Hash of the file bytes (std SipHash with fixed keys: stable across runs of one toolchain).
pub fn content_hash(path: &Path) -> std::io::Result<String> {
    use std::hash::Hasher;
    use std::io::Read;
    let mut f = std::fs::File::open(path)?;
    let mut h = std::hash::DefaultHasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.write(&buf[..n]);
    }
    Ok(format!("{:016x}", h.finish()))
}

/// Version, signature and code hash of `path`. Runs `<path> --version` (clap prints and exits
/// before the daemon touches anything) and, on macOS, `codesign -d -vvv`.
pub fn describe(os: Os, path: &Path) -> BinaryInfo {
    let version = std::process::Command::new(path)
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .map(|l| l.trim().to_string())
        })
        .filter(|v| !v.is_empty());
    let (signature, cdhash) = match os {
        Os::Macos => match inspect_full(path) {
            Ok((s, h)) => (Some(Ok(s)), h),
            Err(e) => (Some(Err(e)), None),
        },
        Os::Linux => (None, None),
    };
    let code_hash = cdhash
        .map(|h| format!("cdhash:{h}"))
        .or_else(|| content_hash(path).ok().map(|h| format!("content:{h}")));
    BinaryInfo {
        version,
        signature,
        code_hash,
    }
}

/// Name of the local code-signing identity made by `scripts/dev-cert.sh`.
pub const DEV_IDENTITY: &str = "Little Helper Dev";

/// Environment override of [`DEV_IDENTITY`] (same variable as `scripts/dev-sign.sh`).
pub const DEV_IDENTITY_ENV: &str = "LH_DEV_IDENTITY";

/// Entitlements of `lhd` (calendar access under the hardened runtime), the same file
/// `scripts/dev-sign.sh` uses.
pub const LHD_ENTITLEMENTS: &str = include_str!("../../../scripts/entitlements/lhd.plist");

/// SHA-1 of the identity `name` in `security find-identity -p codesigning` output, e.g.
/// `  1) 0123…ABCD "Little Helper Dev" (CSSMERR_TP_NOT_TRUSTED)` (like `dev-sign.sh`: not only
/// "valid" identities, a self-signed one is not trusted by the system policy).
pub fn parse_find_identity(output: &str, name: &str) -> Option<String> {
    let quoted = format!("\"{name}\"");
    output.lines().find_map(|l| {
        if !l.contains(&quoted) {
            return None;
        }
        let hash = l.split_whitespace().nth(1)?;
        (hash.len() == 40 && hash.chars().all(|c| c.is_ascii_hexdigit())).then(|| hash.to_string())
    })
}

/// Signs a binary like `scripts/dev-sign.sh` (spec: service-autostart "Sign ad-hoc builds on
/// update"): the "Little Helper Dev" identity, a fixed identifier, the hardened runtime and the
/// binary's entitlements. Programs are explicit so tests use fakes.
#[derive(Debug, Clone)]
pub struct DevSigner {
    pub security: std::path::PathBuf,
    pub codesign: std::path::PathBuf,
    pub identity: String,
}

impl DevSigner {
    /// `/usr/bin/security`, `/usr/bin/codesign`, identity from `LH_DEV_IDENTITY` or the default.
    pub fn system() -> DevSigner {
        DevSigner {
            security: "/usr/bin/security".into(),
            codesign: "/usr/bin/codesign".into(),
            identity: std::env::var(DEV_IDENTITY_ENV)
                .ok()
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| DEV_IDENTITY.to_string()),
        }
    }

    /// The SHA-1 of the identity, `None` when it does not exist. Lists certificates only (no
    /// private key access, no dialog).
    pub fn find_identity(&self) -> Result<Option<String>, String> {
        let out = std::process::Command::new(&self.security)
            .args(["find-identity", "-p", "codesigning"])
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| format!("cannot run {}: {e}", self.security.display()))?;
        Ok(parse_find_identity(
            &String::from_utf8_lossy(&out.stdout),
            &self.identity,
        ))
    }

    /// Sign `binary` in place as `identifier` with `entitlements` (plist text). Fails with a hint
    /// to `scripts/dev-cert.sh` when the identity does not exist.
    pub fn sign(
        &self,
        binary: &Path,
        identifier: &str,
        entitlements: Option<&str>,
    ) -> Result<(), String> {
        let Some(hash) = self.find_identity()? else {
            return Err(format!(
                "code-signing identity \"{}\" not found (create it once with `scripts/dev-cert.sh`)",
                self.identity
            ));
        };
        let ent = match entitlements {
            Some(text) => {
                let mut f = tempfile::Builder::new()
                    .prefix("lh-entitlements")
                    .suffix(".plist")
                    .tempfile()
                    .map_err(|e| format!("cannot write entitlements: {e}"))?;
                std::io::Write::write_all(&mut f, text.as_bytes())
                    .map_err(|e| format!("cannot write entitlements: {e}"))?;
                Some(f)
            }
            None => None,
        };
        let mut cmd = std::process::Command::new(&self.codesign);
        cmd.args(["--force", "--sign", &hash, "--identifier", identifier])
            .args(["--options", "runtime"]);
        if let Some(f) = &ent {
            cmd.arg("--entitlements").arg(f.path());
        }
        let out = cmd
            .arg(binary)
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| format!("cannot run {}: {e}", self.codesign.display()))?;
        if !out.status.success() {
            return Err(format!(
                "codesign failed for {}: {}",
                binary.display(),
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_find_identity_output() {
        let out = "\nPolicy: Code Signing\n  Matching identities\n  1) 0123456789ABCDEF0123456789ABCDEF01234567 \"Little Helper Dev\" (CSSMERR_TP_NOT_TRUSTED)\n     1 identities found\n";
        assert_eq!(
            parse_find_identity(out, DEV_IDENTITY).as_deref(),
            Some("0123456789ABCDEF0123456789ABCDEF01234567")
        );
        assert_eq!(parse_find_identity(out, "Other"), None);
        assert_eq!(
            parse_find_identity("     0 identities found\n", DEV_IDENTITY),
            None
        );
        assert!(LHD_ENTITLEMENTS.contains("personal-information.calendars"));
    }

    /// Fake `security` / `codesign` scripts: the signer passes the identity hash, identifier,
    /// runtime option and entitlements file to codesign.
    #[cfg(unix)]
    #[test]
    fn dev_signer_runs_codesign_with_fakes() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let script = |name: &str, body: &str| {
            let p = t.path().join(name);
            std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
            p
        };
        let log = t.path().join("codesign.log");
        let security = script(
            "security",
            "echo '  1) 0123456789ABCDEF0123456789ABCDEF01234567 \"Little Helper Dev\" (CSSMERR_TP_NOT_TRUSTED)'",
        );
        let codesign = script(
            "codesign",
            &format!(
                "for a in \"$@\"; do case \"$a\" in *.plist) cat \"$a\" >> {log};; esac; done\necho \"$@\" >> {log}",
                log = log.display()
            ),
        );
        let bin = t.path().join("lhd");
        std::fs::write(&bin, "x").unwrap();
        let s = DevSigner {
            security,
            codesign,
            identity: DEV_IDENTITY.into(),
        };
        s.sign(&bin, "dev.littlehelper.lhd", Some(LHD_ENTITLEMENTS))
            .unwrap();
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(text.contains("personal-information.calendars"), "{text}");
        assert!(
            text.contains("--force --sign 0123456789ABCDEF0123456789ABCDEF01234567 --identifier dev.littlehelper.lhd --options runtime --entitlements"),
            "{text}"
        );
        assert!(
            text.trim_end().ends_with(&bin.display().to_string()),
            "{text}"
        );
        // Missing identity: a hint to dev-cert.sh, codesign not run.
        let none = DevSigner {
            security: script("security2", "echo '     0 identities found'"),
            ..s.clone()
        };
        std::fs::remove_file(&log).unwrap();
        let e = none.sign(&bin, "dev.littlehelper.lhd", None).unwrap_err();
        assert!(e.contains("scripts/dev-cert.sh"), "{e}");
        assert!(!log.exists());
        // A failing codesign is reported.
        let failing = DevSigner {
            codesign: script("codesign2", "echo 'no key' >&2; exit 1"),
            ..s
        };
        let e = failing
            .sign(&bin, "dev.littlehelper.lhd", None)
            .unwrap_err();
        assert!(e.contains("no key"), "{e}");
    }

    /// Real output for a `cargo build` binary on Apple Silicon.
    const ADHOC: &str = "Executable=/x/target/debug/lhd
Identifier=lhd
Format=Mach-O thin (arm64)
CodeDirectory v=20400 size=505628 flags=0x20002(adhoc,linker-signed) hashes=15798+0 location=embedded
Signature=adhoc
Info.plist=not bound
TeamIdentifier=not set
Sealed Resources=none
Internal requirements=none
";

    /// Real output after `scripts/dev-sign.sh` (self-signed certificate).
    const DEV_SIGNED: &str = "Executable=/x/target/debug/lhd
Identifier=dev.littlehelper.lhd
Format=Mach-O thin (arm64)
CodeDirectory v=20500 size=505717 flags=0x10000(runtime) hashes=15798+2 location=embedded
Signature size=1683
Signed Time=1 Dec 2026 at 14:43:58
Info.plist=not bound
TeamIdentifier=not set
Runtime Version=15.5.0
Sealed Resources=none
Internal requirements count=1 size=96
";

    #[test]
    fn parses_codesign_output() {
        assert_eq!(parse_codesign_display(ADHOC), Signature::AdHoc);
        assert_eq!(
            parse_codesign_display(DEV_SIGNED),
            Signature::Certificate {
                identifier: "dev.littlehelper.lhd".into()
            }
        );
        assert_eq!(
            parse_codesign_display("/x/lhd: code object is not signed at all"),
            Signature::Unsigned
        );
        assert_eq!(
            parse_cdhash(
                "Hash type=sha256 size=32\nCDHash=5249c6336f79661b23f1c9e0f12bda9ee9ef03f1\n"
            ),
            Some("5249c6336f79661b23f1c9e0f12bda9ee9ef03f1".into())
        );
        assert_eq!(parse_cdhash(ADHOC), None);
        assert!(Signature::AdHoc.changes_on_rebuild());
        assert!(!parse_codesign_display(DEV_SIGNED).changes_on_rebuild());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn inspects_a_real_binary() {
        // Test binaries are ad-hoc (linker) signed by cargo on Apple Silicon; on Intel they may be
        // unsigned. Either way never a certificate.
        let exe = std::env::current_exe().unwrap();
        assert!(inspect(&exe).unwrap().changes_on_rebuild());
        let (_, cdhash) = inspect_full(&exe).unwrap();
        assert!(cdhash.is_some_and(|h| h.len() >= 40));
    }

    #[test]
    fn content_hash_identifies_bytes() {
        let t = tempfile::tempdir().unwrap();
        let (a, b, c) = (t.path().join("a"), t.path().join("b"), t.path().join("c"));
        std::fs::write(&a, "one").unwrap();
        std::fs::write(&b, "one").unwrap();
        std::fs::write(&c, "two").unwrap();
        assert_eq!(content_hash(&a).unwrap(), content_hash(&b).unwrap());
        assert_ne!(content_hash(&a).unwrap(), content_hash(&c).unwrap());
        // Linux: no codesign; a file that is not a program has no version but a content hash.
        let info = describe(Os::Linux, &a);
        assert_eq!(info.signature, None);
        assert_eq!(info.version, None);
        assert!(info.code_hash.unwrap().starts_with("content:"));
    }
}
