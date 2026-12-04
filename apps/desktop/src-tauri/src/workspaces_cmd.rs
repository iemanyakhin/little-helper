//! Tauri commands of the Projects screens and the composer's project picker (specs:
//! desktop-projects, workspace-links).

use lh_proto::Thread;
use lh_proto::workspaces::{
    AdoptPlan, AdoptRequest, CreatedWorkspace, NewWorkspace, PostCreateResult, TemplateInfo,
    TemplateList, Workspace, WorkspaceDetail,
};
use tauri::State;

use crate::core::{Core, Result};

#[tauri::command]
pub async fn workspaces_list(core: State<'_, Core>) -> Result<Vec<Workspace>> {
    core.workspaces_list().await
}

#[tauri::command]
pub async fn workspace_get(core: State<'_, Core>, id: String) -> Result<WorkspaceDetail> {
    core.workspace_get(&id).await
}

#[tauri::command]
pub async fn workspace_create(
    core: State<'_, Core>,
    request: NewWorkspace,
) -> Result<CreatedWorkspace> {
    core.workspace_create(&request).await
}

#[tauri::command]
pub async fn workspace_adopt(core: State<'_, Core>, request: AdoptRequest) -> Result<AdoptPlan> {
    core.workspace_adopt(&request).await
}

#[tauri::command]
pub async fn workspace_rename(
    core: State<'_, Core>,
    id: String,
    name: String,
) -> Result<Workspace> {
    core.workspace_rename(&id, &name).await
}

#[tauri::command]
pub async fn workspace_remove(
    core: State<'_, Core>,
    id: String,
    forget_memory: Option<bool>,
) -> Result<lh_proto::workspaces::WorkspaceRemoved> {
    core.workspace_remove(&id, forget_memory.unwrap_or(false))
        .await
}

#[tauri::command]
pub async fn workspace_post_create(
    core: State<'_, Core>,
    id: String,
    approve: bool,
) -> Result<PostCreateResult> {
    core.workspace_post_create(&id, approve).await
}

#[tauri::command]
pub async fn workspace_link_outcome(
    core: State<'_, Core>,
    id: String,
    project_id: String,
) -> Result<serde_json::Value> {
    core.workspace_link_outcome(&id, &project_id).await
}

#[tauri::command]
pub async fn workspace_unlink_outcome(
    core: State<'_, Core>,
    id: String,
    project_id: String,
) -> Result<serde_json::Value> {
    core.workspace_unlink_outcome(&id, &project_id).await
}

#[tauri::command]
pub async fn templates_list(core: State<'_, Core>) -> Result<TemplateList> {
    core.templates_list().await
}

#[tauri::command]
pub async fn template_get(core: State<'_, Core>, name: String) -> Result<TemplateInfo> {
    core.template_get(&name).await
}

#[tauri::command]
pub async fn set_thread_workspace(
    core: State<'_, Core>,
    thread_id: String,
    workspace_id: Option<String>,
) -> Result<Thread> {
    core.set_thread_workspace(&thread_id, workspace_id).await
}

/// Open the project folder (`target`: `finder`, `terminal`, `vscode`); the path comes from
/// the daemon, the program from `lh_platform::open`.
#[tauri::command]
pub async fn workspace_open(
    core: State<'_, Core>,
    id: String,
    target: String,
) -> Result<Workspace> {
    core.workspace_open(&id, &target, lh_platform::open::open)
        .await
}

/// Threads by project, archive or search (change add-chat-organization).
#[tauri::command]
pub async fn threads_query(
    core: State<'_, Core>,
    query: Option<lh_proto::ThreadQuery>,
) -> Result<Vec<Thread>> {
    core.threads_query(query.unwrap_or_default()).await
}

/// Rename, pin, archive or move a thread.
#[tauri::command]
pub async fn thread_update(
    core: State<'_, Core>,
    thread_id: String,
    change: crate::core::threads::ThreadChange,
) -> Result<Thread> {
    core.thread_update(&thread_id, change).await
}

/// Delete a thread; `thread_restore` undoes it.
#[tauri::command]
pub async fn thread_delete(
    core: State<'_, Core>,
    thread_id: String,
) -> Result<lh_proto::ThreadDeleted> {
    core.thread_delete(&thread_id).await
}

#[tauri::command]
pub async fn thread_restore(core: State<'_, Core>, thread_id: String) -> Result<Thread> {
    core.thread_restore(&thread_id).await
}
