//! Little Helper model providers (spec: model-providers).
//!
//! One streaming chat contract ([`ChatRequest`] → stream of [`Event`]) over three wire
//! protocols: OpenAI Responses, Anthropic Messages and OpenAI Chat Completions. Vendors
//! (OpenAI, Kimi, Anthropic, OpenRouter, Ollama, …) are configuration ([`config`]).

pub mod client;
pub mod config;
mod error;
#[cfg(feature = "mock")]
pub mod mock;
pub mod protocol;
mod secret;
pub mod sse;
mod types;

pub use client::{Client, KeyStatus, RetryPolicy, init_tls};
pub use config::{KeySource, ProtocolKind, ProviderConfig, Registry};
pub use error::{ErrorKind, ModelError};
pub use secret::Secret;
pub use types::*;
