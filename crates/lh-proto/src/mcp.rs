//! MCP client API types (change add-mcp-client): `/v1/mcp/servers`. The memory MCP *server*
//! (`/v1/mcp`, `/v1/mcp/log`) has its own types in the crate root.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::Risk;

/// One server as written in `mcp.yaml` (user: `<config>/mcp.yaml`, project:
/// `<project>/.lh/mcp.yaml`, both under `servers:`). Values in `env` and `headers` may hold
/// `${secret:<account>}`, filled from the daemon's secret store when connecting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct McpServerConfig {
    /// `stdio` (a local program) or `http` (streamable HTTP).
    pub transport: String,
    /// stdio: the program (no shell).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// stdio: working folder (default: the project folder, else home).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// http: the endpoint (`https://`, or `http://` on loopback).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    /// `false` keeps the entry without connecting.
    #[serde(skip_serializing_if = "is_true")]
    pub enabled: bool,
    /// Risk per tool name or `*`-pattern: `read`, `write`, `external` or `off` (hidden).
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tools: BTreeMap<String, String>,
    /// Use the server's `readOnlyHint` for tools without a rule (default on).
    #[serde(skip_serializing_if = "is_true")]
    pub trust_read_only_hint: bool,
    /// Seconds one tool call may take (default 60).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout_s: Option<u64>,
}

fn is_true(b: &bool) -> bool {
    *b
}

impl Default for McpServerConfig {
    fn default() -> Self {
        McpServerConfig {
            transport: String::new(),
            command: None,
            args: Vec::new(),
            env: BTreeMap::new(),
            cwd: None,
            url: None,
            headers: BTreeMap::new(),
            enabled: true,
            tools: BTreeMap::new(),
            trust_read_only_hint: true,
            timeout_s: None,
        }
    }
}

impl McpServerConfig {
    pub fn new(transport: &str) -> McpServerConfig {
        McpServerConfig {
            transport: transport.into(),
            ..McpServerConfig::default()
        }
    }
}

/// A configured server and its connection state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpServerInfo {
    pub name: String,
    /// `user` or `project`.
    pub scope: String,
    /// Project id for project servers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    pub transport: String,
    /// Command line or URL as configured (secret placeholders, never values).
    pub target: String,
    pub enabled: bool,
    /// `connected`, `not_connected`, `error` or `disabled`.
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Tools offered to the model (hidden ones not counted).
    pub tools: usize,
    /// Negotiated MCP protocol version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol: Option<String>,
    /// `serverInfo` name and version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// Secret accounts the config refers to that the store lacks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_secrets: Vec<String>,
    pub config: McpServerConfig,
}

/// `GET /v1/mcp/servers[?workspace=]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpServerList {
    pub servers: Vec<McpServerInfo>,
}

/// `POST /v1/mcp/servers`: add or replace a server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewMcpServer {
    pub name: String,
    /// Write into this project's `.lh/mcp.yaml` instead of the user's `mcp.yaml`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    pub config: McpServerConfig,
    /// Replace a server with the same name.
    #[serde(default)]
    pub replace: bool,
}

/// One tool of a server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpToolInfo {
    /// Name on the server.
    pub name: String,
    /// Name the model sees (`mcp__<server>__<tool>`).
    pub exposed: String,
    pub description: String,
    pub risk: Risk,
    /// Hidden by an `off` rule.
    pub hidden: bool,
    /// Where the risk came from: `rule`, `read_only_hint` or `default`.
    pub risk_from: String,
}

/// `GET /v1/mcp/servers/{name}/tools[?workspace=]` (connects when needed).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct McpToolList {
    pub server: McpServerInfo,
    pub tools: Vec<McpToolInfo>,
}

/// `DELETE /v1/mcp/servers/{name}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerRemoved {
    pub name: String,
    /// The file the entry was removed from.
    pub file: String,
}
