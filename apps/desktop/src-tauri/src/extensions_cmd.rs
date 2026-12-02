//! Tauri commands of the «Расширения» screen (spec: desktop-extensions).

use lh_proto::mcp::{McpServerInfo, McpServerList, McpServerRemoved, McpToolList, NewMcpServer};
use lh_proto::routing::{RoutingPolicy, RoutingView};
use lh_proto::skills::{ImportReport, ImportSkills, SkillList, SkillRemoved};
use tauri::State;

use crate::core::{Core, Result};

#[tauri::command]
pub async fn skills_list(core: State<'_, Core>) -> Result<SkillList> {
    core.skills_list().await
}

#[tauri::command]
pub async fn skills_import(core: State<'_, Core>, request: ImportSkills) -> Result<ImportReport> {
    core.skills_import(&request).await
}

#[tauri::command]
pub async fn skill_remove(core: State<'_, Core>, name: String) -> Result<SkillRemoved> {
    core.skill_remove(&name).await
}

#[tauri::command]
pub async fn mcp_servers(core: State<'_, Core>) -> Result<McpServerList> {
    core.mcp_servers().await
}

#[tauri::command]
pub async fn mcp_server_add(core: State<'_, Core>, request: NewMcpServer) -> Result<McpServerInfo> {
    core.mcp_server_add(&request).await
}

#[tauri::command]
pub async fn mcp_server_remove(core: State<'_, Core>, name: String) -> Result<McpServerRemoved> {
    core.mcp_server_remove(&name).await
}

#[tauri::command]
pub async fn mcp_server_tools(core: State<'_, Core>, name: String) -> Result<McpToolList> {
    core.mcp_server_tools(&name).await
}

#[tauri::command]
pub async fn routing_view(core: State<'_, Core>) -> Result<RoutingView> {
    core.routing_view().await
}

#[tauri::command]
pub async fn routing_save(core: State<'_, Core>, policy: RoutingPolicy) -> Result<RoutingView> {
    core.routing_save(&policy).await
}
