//! Tauri commands of «Сделано · Отменить», project grants (change undoable-actions) and the
//! meeting brief (change people-ux-p1).

use lh_proto::people::PersonPrep;
use lh_proto::{ProjectGrants, UndoEntry, UndoList};
use tauri::State;

use crate::core::{Core, Result};

#[tauri::command]
pub async fn undo_action(core: State<'_, Core>, id: String) -> Result<UndoEntry> {
    core.undo_action(&id).await
}

#[tauri::command]
pub async fn undo_list(core: State<'_, Core>, thread_id: Option<String>) -> Result<UndoList> {
    core.undo_list(thread_id.as_deref()).await
}

#[tauri::command]
pub async fn project_grants(core: State<'_, Core>, workspace_id: String) -> Result<ProjectGrants> {
    core.project_grants(&workspace_id).await
}

#[tauri::command]
pub async fn revoke_project_grant(
    core: State<'_, Core>,
    workspace_id: String,
    tool: String,
) -> Result<()> {
    core.revoke_project_grant(&workspace_id, &tool).await
}

#[tauri::command]
pub async fn person_prepare(core: State<'_, Core>, id: String) -> Result<PersonPrep> {
    core.person_prepare(&id).await
}

#[tauri::command]
pub async fn inbox_delete(core: State<'_, Core>, id: String) -> Result<lh_proto::InboxDeleted> {
    core.inbox_delete(&id).await
}
