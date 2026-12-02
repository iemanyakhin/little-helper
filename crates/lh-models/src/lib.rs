//! Little Helper model providers (spec: model-providers).
//!
//! One streaming chat contract ([`ChatRequest`] → stream of [`Event`]) over three wire
//! protocols: OpenAI Responses, Anthropic Messages and OpenAI Chat Completions. Vendors
//! (OpenAI, Kimi, Anthropic, OpenRouter, Ollama, …) are configuration ([`config`]).

pub mod auth;
pub mod client;
pub mod config;
mod error;
#[cfg(feature = "mock")]
pub mod mock;
pub mod protocol;
mod secret;
pub use lh_proto::sse;
mod types;

pub use client::{Client, KeyStatus, RetryPolicy, TokenSource, init_tls};
pub use config::{GenerationDefaults, KeySource, ProtocolKind, ProviderConfig, Registry};
pub use error::{ErrorKind, ModelError};
pub use protocol::siwc::CatalogModel;
pub use secret::Secret;
pub use types::*;
