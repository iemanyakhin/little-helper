//! «Сделано · Отменить» and project grants (change undoable-actions; daemon API `/v1/undo*`,
//! `/v1/workspaces/{id}/grants*`), and the meeting brief of a person (change people-ux-p1).

use std::time::Duration;

use lh_proto::people::PersonPrep;
use lh_proto::{ProjectGrants, UndoEntry, UndoList};

use super::{Core, Result, path_segment};

/// The brief asks a model to phrase it.
const PREPARE_TIMEOUT: Duration = Duration::from_secs(150);

impl Core {
    /// Undo one action (`POST /v1/undo/{id}`).
    pub async fn undo_action(&self, id: &str) -> Result<UndoEntry> {
        let id = path_segment(id)?;
        Ok(self
            .daemon()
            .post(&format!("/v1/undo/{id}"), &serde_json::json!({}))
            .await?)
    }

    /// Actions that can still be undone, newest first (`GET /v1/undo[?thread_id=]`).
    pub async fn undo_list(&self, thread_id: Option<&str>) -> Result<UndoList> {
        let path = match thread_id {
            Some(t) => format!("/v1/undo?thread_id={}", path_segment(t)?),
            None => "/v1/undo".to_string(),
        };
        Ok(self.daemon().get(&path).await?)
    }

    /// Tools allowed in every conversation of a project.
    pub async fn project_grants(&self, workspace_id: &str) -> Result<ProjectGrants> {
        let id = path_segment(workspace_id)?;
        Ok(self
            .daemon()
            .get(&format!("/v1/workspaces/{id}/grants"))
            .await?)
    }

    pub async fn revoke_project_grant(&self, workspace_id: &str, tool: &str) -> Result<()> {
        let id = path_segment(workspace_id)?;
        let tool = path_segment(tool)?;
        Ok(self
            .daemon()
            .delete_empty(&format!("/v1/workspaces/{id}/grants/{tool}"))
            .await?)
    }

    /// Take back a fresh capture (`DELETE /v1/inbox/{id}`, «Записано · Отменить»).
    pub async fn inbox_delete(&self, id: &str) -> Result<lh_proto::InboxDeleted> {
        Ok(self.daemon().delete_inbox_item(path_segment(id)?).await?)
    }

    /// «Подготовиться к встрече» (`POST /v1/people/{ref}/prepare`).
    pub async fn person_prepare(&self, id: &str) -> Result<PersonPrep> {
        Ok(self
            .daemon()
            .post_with_timeout(
                &format!("/v1/people/{}/prepare", lh_client::encode(id)),
                &serde_json::json!({}),
                PREPARE_TIMEOUT,
            )
            .await?)
    }
}
