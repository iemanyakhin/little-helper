//! Everything that differs between macOS and Linux lives here, behind plain functions or traits.
//! No `unsafe` code: OS frameworks without a safe Rust API run in helper processes (ADR 0008).
#![forbid(unsafe_code)]

pub mod autostart;
pub mod browser;
pub mod calendar;
pub mod fs;
pub mod open;
pub mod paths;
pub mod sandbox;
pub mod secrets;
pub mod signing;
pub mod speech;
