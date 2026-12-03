//! Shared domain types for Little Helper. Grows with later changes (threads, facts, items…).

pub mod errors;
pub mod i18n;
pub mod tool_names;

#[cfg(test)]
mod ui_catalog;

/// Version of the Little Helper workspace (all crates share it).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Operating system family Little Helper runs on (`"macos"`, `"linux"`, …).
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
