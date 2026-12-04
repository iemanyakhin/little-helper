//! Workspace project commands of the Projects screens and the composer's project picker
//! (specs: desktop-projects, workspace-links; daemon API: `/v1/workspaces`, `/v1/templates`).

use std::path::Path;

use lh_platform::open::OpenTarget;
use lh_proto::Thread;
use lh_proto::workspaces::{
    AdoptPlan, AdoptRequest, CreatedWorkspace, NewWorkspace, PostCreateRequest, PostCreateResult,
    TemplateInfo, TemplateList, Workspace, WorkspaceDetail, WorkspaceList, WorkspacePatch,
};

use super::{CmdError, Core, Result, path_segment};

impl Core {
    /// Registered projects, most recently opened first (statuses refreshed by the daemon).
    pub async fn workspaces_list(&self) -> Result<Vec<Workspace>> {
        Ok(self
            .daemon()
            .get::<WorkspaceList>("/v1/workspaces")
            .await?
            .workspaces)
    }

    /// One project with git state, facts, linked outcomes, goals, threads and pending
    /// post-create commands.
    pub async fn workspace_get(&self, id: &str) -> Result<WorkspaceDetail> {
        let id = path_segment(id)?;
        Ok(self.daemon().get(&format!("/v1/workspaces/{id}")).await?)
    }

    /// Create a project from a template. Post-create commands run only when the request
    /// says `approve_post_create` (the dialog showed them and the user ticked the box).
    pub async fn workspace_create(&self, req: &NewWorkspace) -> Result<CreatedWorkspace> {
        if req.name.trim().is_empty() {
            return Err(CmdError::new("invalid_request", "empty project name"));
        }
        Ok(self.daemon().post("/v1/workspaces", req).await?)
    }

    /// Add an existing folder: without `confirm` the daemon only answers the plan.
    pub async fn workspace_adopt(&self, req: &AdoptRequest) -> Result<AdoptPlan> {
        if req.path.trim().is_empty() {
            return Err(CmdError::new("invalid_request", "empty folder path"));
        }
        Ok(self.daemon().post("/v1/workspaces/adopt", req).await?)
    }

    /// Rename (the daemon writes `.lh/project.yaml` first, then the registry).
    pub async fn workspace_rename(&self, id: &str, name: &str) -> Result<Workspace> {
        let id = path_segment(id)?;
        let name = name.trim();
        if name.is_empty() {
            return Err(CmdError::new("invalid_request", "empty project name"));
        }
        Ok(self
            .daemon()
            .patch(
                &format!("/v1/workspaces/{id}"),
                &WorkspacePatch {
                    name: Some(name.to_string()),
                },
            )
            .await?)
    }

    /// Remove from the list: the folder and its files stay. With `forget_memory` the
    /// project's memory facts are erased too (change project-rm-memory).
    pub async fn workspace_remove(
        &self,
        id: &str,
        forget_memory: bool,
    ) -> Result<lh_proto::workspaces::WorkspaceRemoved> {
        let id = path_segment(id)?;
        let q = if forget_memory {
            "?forget_memory=true"
        } else {
            ""
        };
        Ok(self
            .daemon()
            .delete(&format!("/v1/workspaces/{id}{q}"))
            .await?)
    }

    /// Run (`approve`) or drop the pending post-create commands.
    pub async fn workspace_post_create(&self, id: &str, approve: bool) -> Result<PostCreateResult> {
        let id = path_segment(id)?;
        Ok(self
            .daemon()
            .post(
                &format!("/v1/workspaces/{id}/post-create"),
                &PostCreateRequest { approve },
            )
            .await?)
    }

    /// Link a task project (outcome) to the project.
    pub async fn workspace_link_outcome(
        &self,
        id: &str,
        project_id: &str,
    ) -> Result<serde_json::Value> {
        let id = path_segment(id)?;
        let pid = path_segment(project_id)?;
        Ok(self
            .daemon()
            .put(
                &format!("/v1/workspaces/{id}/outcomes/{pid}"),
                &serde_json::json!({}),
            )
            .await?)
    }

    pub async fn workspace_unlink_outcome(
        &self,
        id: &str,
        project_id: &str,
    ) -> Result<serde_json::Value> {
        let id = path_segment(id)?;
        let pid = path_segment(project_id)?;
        Ok(self
            .daemon()
            .delete(&format!("/v1/workspaces/{id}/outcomes/{pid}"))
            .await?)
    }

    /// Built-in and saved templates with `projects.root`.
    pub async fn templates_list(&self) -> Result<TemplateList> {
        Ok(self.daemon().get("/v1/templates").await?)
    }

    pub async fn template_get(&self, name: &str) -> Result<TemplateInfo> {
        let name = path_segment(name)?;
        Ok(self.daemon().get(&format!("/v1/templates/{name}")).await?)
    }

    /// Link a thread to a workspace project (`None` unlinks; spec: workspace-links).
    pub async fn set_thread_workspace(
        &self,
        thread_id: &str,
        workspace_id: Option<String>,
    ) -> Result<Thread> {
        let patch = lh_proto::ThreadPatch {
            workspace_id: Some(workspace_id.filter(|w| !w.trim().is_empty())),
            ..Default::default()
        };
        Ok(self
            .daemon()
            .patch_thread(path_segment(thread_id)?, &patch)
            .await?)
    }

    /// Open the project folder in Finder, a terminal or VS Code. The path comes from the
    /// daemon's registry, never from the page; `run` starts the program
    /// (`lh_platform::open::open` in the app, a recorder in tests). Marks the project opened.
    pub async fn workspace_open(
        &self,
        id: &str,
        target: &str,
        run: impl FnOnce(OpenTarget, &Path) -> std::io::Result<()>,
    ) -> Result<Workspace> {
        let target = OpenTarget::parse(target).ok_or_else(|| {
            CmdError::new(
                "invalid_request",
                format!("unknown target `{target}`; expected finder, terminal or vscode"),
            )
        })?;
        let id = path_segment(id)?;
        let d = self.daemon();
        let detail: WorkspaceDetail = d.get(&format!("/v1/workspaces/{id}")).await?;
        let ws = detail.workspace;
        let path = Path::new(&ws.path);
        if ws.status == "missing" || !path.is_dir() {
            return Err(CmdError::new(
                "missing",
                format!("the project folder {} is not available", ws.path),
            ));
        }
        run(target, path)
            .map_err(|e| CmdError::new("failed", format!("cannot open {}: {e}", ws.path)))?;
        Ok(d.post(
            &format!("/v1/workspaces/{}/open", ws.id),
            &serde_json::json!({}),
        )
        .await?)
    }
}
