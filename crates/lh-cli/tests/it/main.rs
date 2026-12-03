//! All `lh-cli` integration tests in one binary: each `tests/*.rs` used to link its own
//! copy of the crate and its dependencies (~250 MB each in debug). Run one file with
//! `cargo test -p lh-cli --test it <file>::`.

#[path = "../../../lhd/tests/tg_mock/mod.rs"]
mod tg_mock;

mod backup;
mod brief;
mod calendar;
mod capture;
mod chat;
mod chatgpt;
mod clarify;
mod cli;
mod code;
mod dev_signing;
mod eval;
mod goals;
mod index;
mod listen;
mod mcp;
mod mcp_servers;
mod memory;
mod models;
mod office;
mod people;
mod projects;
mod reminders;
mod review;
mod route;
mod say;
mod secrets;
mod settings;
mod skills;
mod tasks;
mod telegram;
