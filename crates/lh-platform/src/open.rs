//! Opening a project folder in the file manager, a terminal or VS Code (spec:
//! desktop-projects; design add-projects §9). No shell: a fixed program with the path as one
//! argument.

use std::path::Path;
use std::process::{Command, Stdio};

use crate::paths::Os;

/// Where to open a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenTarget {
    Finder,
    Terminal,
    VsCode,
}

impl OpenTarget {
    /// `finder`, `terminal` or `vscode` (the names the desktop app sends).
    pub fn parse(s: &str) -> Option<OpenTarget> {
        match s {
            "finder" => Some(OpenTarget::Finder),
            "terminal" => Some(OpenTarget::Terminal),
            "vscode" => Some(OpenTarget::VsCode),
            _ => None,
        }
    }
}

/// Program and arguments that open `path` in `target` on `os`. Pure, so both OS paths are
/// testable anywhere.
pub fn command_for(os: Os, target: OpenTarget, path: &Path) -> (&'static str, Vec<String>) {
    let p = path.to_string_lossy().into_owned();
    match (os, target) {
        (Os::Macos, OpenTarget::Finder) => ("open", vec![p]),
        (Os::Macos, OpenTarget::Terminal) => ("open", vec!["-a".into(), "Terminal".into(), p]),
        (Os::Macos, OpenTarget::VsCode) => {
            ("open", vec!["-a".into(), "Visual Studio Code".into(), p])
        }
        (Os::Linux, OpenTarget::Finder) => ("xdg-open", vec![p]),
        (Os::Linux, OpenTarget::Terminal) => (
            "x-terminal-emulator",
            vec![format!("--working-directory={p}")],
        ),
        (Os::Linux, OpenTarget::VsCode) => ("code", vec![p]),
    }
}

/// Open `path` in `target` on this OS without waiting for the program; its output is
/// discarded.
pub fn open(target: OpenTarget, path: &Path) -> std::io::Result<()> {
    let (program, args) = command_for(Os::current(), target, path);
    Command::new(program)
        .args(args)
        .current_dir(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
}

/// Program and arguments that open a document in its default app (`reveal: false`) or
/// show it selected in the file manager (`reveal: true`; on Linux: open its folder). Pure,
/// so both OS paths are testable anywhere (spec: desktop-search).
pub fn file_command_for(os: Os, reveal: bool, path: &Path) -> (&'static str, Vec<String>) {
    let p = path.to_string_lossy().into_owned();
    match (os, reveal) {
        (Os::Macos, false) => ("open", vec![p]),
        (Os::Macos, true) => ("open", vec!["-R".into(), p]),
        (Os::Linux, false) => ("xdg-open", vec![p]),
        (Os::Linux, true) => (
            "xdg-open",
            vec![path.parent().unwrap_or(path).to_string_lossy().into_owned()],
        ),
    }
}

/// Open a document, or reveal it in the file manager, without waiting; output discarded.
pub fn open_file(path: &Path, reveal: bool) -> std::io::Result<()> {
    let (program, args) = file_command_for(Os::current(), reveal, path);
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

    fn cmd(os: Os, t: OpenTarget) -> (&'static str, Vec<String>) {
        command_for(os, t, Path::new("/home/u/Мой проект"))
    }

    #[test]
    fn open_commands_on_macos() {
        assert_eq!(
            cmd(Os::Macos, OpenTarget::Finder),
            ("open", vec!["/home/u/Мой проект".to_string()])
        );
        assert_eq!(
            cmd(Os::Macos, OpenTarget::Terminal),
            (
                "open",
                vec!["-a".into(), "Terminal".into(), "/home/u/Мой проект".into()]
            )
        );
        assert_eq!(
            cmd(Os::Macos, OpenTarget::VsCode),
            (
                "open",
                vec![
                    "-a".into(),
                    "Visual Studio Code".into(),
                    "/home/u/Мой проект".into()
                ]
            )
        );
    }

    #[test]
    fn open_commands_on_linux() {
        assert_eq!(
            cmd(Os::Linux, OpenTarget::Finder),
            ("xdg-open", vec!["/home/u/Мой проект".to_string()])
        );
        assert_eq!(
            cmd(Os::Linux, OpenTarget::Terminal),
            (
                "x-terminal-emulator",
                vec!["--working-directory=/home/u/Мой проект".to_string()]
            )
        );
        assert_eq!(
            cmd(Os::Linux, OpenTarget::VsCode),
            ("code", vec!["/home/u/Мой проект".to_string()])
        );
    }

    #[test]
    fn file_open_and_reveal_commands() {
        let p = Path::new("/home/u/Бюджет.xlsx");
        assert_eq!(
            file_command_for(Os::Macos, false, p),
            ("open", vec!["/home/u/Бюджет.xlsx".to_string()])
        );
        assert_eq!(
            file_command_for(Os::Macos, true, p),
            ("open", vec!["-R".into(), "/home/u/Бюджет.xlsx".into()])
        );
        assert_eq!(
            file_command_for(Os::Linux, false, p),
            ("xdg-open", vec!["/home/u/Бюджет.xlsx".to_string()])
        );
        assert_eq!(
            file_command_for(Os::Linux, true, p),
            ("xdg-open", vec!["/home/u".to_string()])
        );
    }

    #[test]
    fn targets_parse_from_app_names() {
        assert_eq!(OpenTarget::parse("finder"), Some(OpenTarget::Finder));
        assert_eq!(OpenTarget::parse("terminal"), Some(OpenTarget::Terminal));
        assert_eq!(OpenTarget::parse("vscode"), Some(OpenTarget::VsCode));
        assert_eq!(OpenTarget::parse("sh -c x"), None);
    }
}
