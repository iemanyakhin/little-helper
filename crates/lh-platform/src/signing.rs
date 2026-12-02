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

#[cfg(test)]
mod tests {
    use super::*;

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
