//! Code signatures of our binaries on macOS (spec: dev-signing, "Doctor signing check").
//!
//! The Keychain trusts a program by its designated requirement. An ad-hoc signature (what
//! `cargo build` produces on Apple Silicon) pins the binary's hash, so each rebuild looks like a
//! new program; a certificate signature (`scripts/dev-sign.sh`) stays the same across rebuilds.

use std::path::Path;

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

/// Run `/usr/bin/codesign -d -v` on `path` and parse it (macOS only).
pub fn inspect(path: &Path) -> Result<Signature, String> {
    let out = std::process::Command::new("/usr/bin/codesign")
        .args(["-d", "-v"])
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
    Ok(sig)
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
    }
}
