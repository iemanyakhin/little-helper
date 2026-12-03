//! Thread organization for the chat list and the project page (change add-chat-organization):
//! filters, rename, move, pin, archive, delete with undo.

use lh_proto::{Thread, ThreadDeleted, ThreadPatch, ThreadQuery};
use serde::Deserialize;

use super::{Core, Result, path_segment};

/// What the window changes in a thread; absent fields stay as they are.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThreadChange {
    pub title: Option<String>,
    pub pinned: Option<bool>,
    pub archived: Option<bool>,
    /// Move to this workspace project; `""` means no project.
    pub workspace_id: Option<String>,
}

impl ThreadChange {
    pub fn patch(self) -> ThreadPatch {
        ThreadPatch {
            title: self.title,
            pinned: self.pinned,
            archived: self.archived,
            workspace_id: self
                .workspace_id
                .map(|w| Some(w).filter(|w| !w.trim().is_empty())),
            ..ThreadPatch::default()
        }
    }
}

impl Core {
    /// Threads by project, archive or search (`GET /v1/threads?…`).
    pub async fn threads_query(&self, q: ThreadQuery) -> Result<Vec<Thread>> {
        Ok(self.daemon().query_threads(&q).await?)
    }

    pub async fn thread_update(&self, thread_id: &str, change: ThreadChange) -> Result<Thread> {
        let id = path_segment(thread_id)?;
        Ok(self.daemon().organize_thread(id, &change.patch()).await?)
    }

    pub async fn thread_delete(&self, thread_id: &str) -> Result<ThreadDeleted> {
        Ok(self
            .daemon()
            .delete_thread(path_segment(thread_id)?)
            .await?)
    }

    pub async fn thread_restore(&self, thread_id: &str) -> Result<Thread> {
        Ok(self
            .daemon()
            .restore_thread(path_segment(thread_id)?)
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_workspace_moves_out_of_the_project() {
        let p = ThreadChange {
            workspace_id: Some(String::new()),
            ..Default::default()
        }
        .patch();
        assert_eq!(p.workspace_id, Some(None));
        let p = ThreadChange {
            pinned: Some(true),
            ..Default::default()
        }
        .patch();
        assert_eq!((p.pinned, p.workspace_id), (Some(true), None));
    }
}
