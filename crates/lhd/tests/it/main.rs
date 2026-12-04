//! All `lhd` integration tests in one binary: each `tests/*.rs` used to link its own
//! copy of the crate and its dependencies (~250 MB each in debug). Run one file with
//! `cargo test -p lhd --test it <file>::`.
//! secrets_log.rs, telegram.rs, telegram_chat.rs stay separate binaries: they install a
//! process-global tracing subscriber to check what `lhd` logs.

#[path = "../common/mod.rs"]
mod common;
#[path = "../tg_mock/mod.rs"]
mod tg_mock;

mod acceptance_fixes;
mod agent;
mod backup;
mod basic_tools;
mod brief;
mod calendar;
mod chatgpt_login;
mod clarify;
mod cli;
mod codex;
mod composer;
mod diagrams;
mod files;
mod goals;
mod http;
mod inbox;
mod insights;
mod lists;
mod logfile;
mod mcp_client;
mod memory;
mod models;
mod office_edit;
mod people;
mod people_delete;
mod plan;
mod reminders;
mod restart;
mod retrieval;
mod review;
mod routing;
mod search_all;
mod secrets;
mod settings;
mod skills;
mod speech;
mod speech_piper;
mod telegram_voice;
mod temporal;
mod thread_organization;
mod threads;
mod undo;
mod voice;
mod workspace_rm_memory;
mod workspaces;
