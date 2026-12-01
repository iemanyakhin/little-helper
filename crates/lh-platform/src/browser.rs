//! Opening a URL in the user's default browser (macOS `open`, Linux `xdg-open`).

use std::process::{Command, Stdio};

use crate::paths::Os;

/// Program and arguments that open `url` on `os`. Pure, so both OS paths are testable anywhere.
pub fn command_for(os: Os, url: &str) -> (&'static str, Vec<String>) {
    match os {
        Os::Macos => ("open", vec![url.to_string()]),
        Os::Linux => ("xdg-open", vec![url.to_string()]),
    }
}

/// Open `url` in the default browser without waiting for it. Output of the opener is discarded
/// (it could echo the URL, which may carry an `id_token_hint`).
pub fn open(url: &str) -> std::io::Result<()> {
    let (program, args) = command_for(Os::current(), url);
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opener_per_os() {
        assert_eq!(command_for(Os::Macos, "http://x/").0, "open");
        assert_eq!(command_for(Os::Linux, "http://x/").0, "xdg-open");
        assert_eq!(command_for(Os::Linux, "http://x/").1, ["http://x/"]);
    }
}
