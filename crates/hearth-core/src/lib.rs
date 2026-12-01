//! Shared domain types for Hearth. Grows with later changes (threads, facts, items…).

/// Version of the Hearth workspace (all crates share it).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Operating system family Hearth runs on (`"macos"`, `"linux"`, …).
pub fn os_name() -> &'static str {
    std::env::consts::OS
}

/// Top-level error type for library crates that do not need their own.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{context}: {path}: {source}")]
    Io {
        context: &'static str,
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
