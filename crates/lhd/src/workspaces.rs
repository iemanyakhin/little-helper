//! Workspace projects in the daemon (specs: projects, project-memory, project-templates,
//! workspace-links): the registry in `lh.db` over `.lh/project.yaml` (the file wins), create
//! from templates, adopt, rename, remove, post-create approval, outcome links, the project
//! memory export to `<project>/.lh/memory/` and SSE events.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use lh_memory::{Filter, Kind, NewFact};
use lh_projects::manifest::Manifest;
use lh_projects::sources::{Sources, expand};
use lh_proto::workspaces::{
    AdoptPlan, AdoptRequest, CreatedWorkspace, LinkedGoal, LinkedOutcome, MemoryExported,
    NewWorkspace, PostCreateResult, SaveTemplate, TemplateInfo, TemplateList, Workspace,
    WorkspaceDetail, WorkspaceEvent, WorkspacePolicy,
};
use tokio::sync::broadcast;

use crate::memory::Memory;
use crate::settings::Settings;
use crate::store::workspaces::WorkspaceRow;
use crate::store::{Store, format_ts};
use crate::temporal::TimeCtx;

/// Quiet time after a memory write before project memory files are written.
pub const EXPORT_DEBOUNCE: Duration = Duration::from_secs(2);

/// Threads listed on a project page.
pub const DETAIL_THREADS: usize = 20;

#[derive(Debug)]
pub enum WorkspaceError {
    Invalid(String),
    NotFound(String),
    Conflict(String),
    Internal(String),
}

impl WorkspaceError {
    pub fn code(&self) -> &'static str {
        match self {
            WorkspaceError::Invalid(_) => "invalid_request",
            WorkspaceError::NotFound(_) => "not_found",
            WorkspaceError::Conflict(_) => "conflict",
            WorkspaceError::Internal(_) => "internal",
        }
    }
}

impl std::fmt::Display for WorkspaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WorkspaceError::Invalid(m)
            | WorkspaceError::NotFound(m)
            | WorkspaceError::Conflict(m)
            | WorkspaceError::Internal(m) => f.write_str(m),
        }
    }
}

impl From<lh_projects::Error> for WorkspaceError {
    fn from(e: lh_projects::Error) -> Self {
        match e.code() {
            "invalid_request" => WorkspaceError::Invalid(e.to_string()),
            "not_found" => WorkspaceError::NotFound(e.to_string()),
            "conflict" => WorkspaceError::Conflict(e.to_string()),
            _ => WorkspaceError::Internal(e.to_string()),
        }
    }
}

impl From<crate::store::StoreError> for WorkspaceError {
    fn from(e: crate::store::StoreError) -> Self {
        WorkspaceError::Internal(e.to_string())
    }
}

impl From<crate::memory::MemoryError> for WorkspaceError {
    fn from(e: crate::memory::MemoryError) -> Self {
        match e {
            crate::memory::MemoryError::Invalid(m) => WorkspaceError::Invalid(m),
            other => WorkspaceError::Internal(other.to_string()),
        }
    }
}

pub type Result<T, E = WorkspaceError> = std::result::Result<T, E>;

/// Directories a project must never be created in, and where templates live.
#[derive(Debug, Clone)]
pub struct Dirs {
    pub data: PathBuf,
    pub config: PathBuf,
    pub cache: PathBuf,
    pub home: PathBuf,
}

pub struct Workspaces {
    store: Store,
    memory: Arc<Memory>,
    settings: Settings,
    time: Arc<TimeCtx>,
    dirs: Dirs,
    events: broadcast::Sender<WorkspaceEvent>,
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| WorkspaceError::Internal(format!("task failed: {e}")))?
}

/// `ok`, `missing` or `mismatch` of a registry row against its folder.
fn status_of(
    row: &WorkspaceRow,
    m: &std::result::Result<Option<Manifest>, lh_projects::Error>,
) -> &'static str {
    match m {
        Ok(Some(m)) if m.id == row.id => "ok",
        Ok(Some(_)) | Err(_) => {
            if Path::new(&row.path).is_dir() {
                "mismatch"
            } else {
                "missing"
            }
        }
        Ok(None) => "missing",
    }
}

fn wire(row: &WorkspaceRow, status: &str) -> Workspace {
    Workspace {
        id: row.id.clone(),
        name: row.name.clone(),
        path: row.path.clone(),
        template: row.template.clone(),
        created_at: row.created_at.clone(),
        last_opened_at: row.last_opened_at.clone(),
        status: status.into(),
        memory_scope: lh_projects::scope_of(&row.id),
    }
}

impl Workspaces {
    pub fn new(
        store: Store,
        memory: Arc<Memory>,
        settings: Settings,
        time: Arc<TimeCtx>,
        dirs: Dirs,
    ) -> Workspaces {
        Workspaces {
            store,
            memory,
            settings,
            time,
            dirs,
            events: broadcast::channel(64).0,
        }
    }

    /// Changes from now on (SSE `workspace`).
    pub fn subscribe(&self) -> broadcast::Receiver<WorkspaceEvent> {
        self.events.subscribe()
    }

    fn emit(&self, kind: &str, id: &str) {
        let _ = self.events.send(WorkspaceEvent {
            kind: kind.into(),
            id: id.into(),
        });
    }

    fn now(&self) -> String {
        format_ts((self.time.clock)())
    }

    pub fn sources(&self) -> Sources {
        Sources {
            user_dir: self.dirs.data.join("templates"),
            cache_dir: self.dirs.cache.join("templates"),
            home: self.dirs.home.clone(),
        }
    }

    /// `projects.root`, expanded.
    pub fn root(&self) -> PathBuf {
        expand(
            self.settings.current().projects.root.trim(),
            &self.dirs.home,
        )
    }

    // ---- templates

    pub async fn templates(&self) -> Result<TemplateList> {
        let s = self.sources();
        let templates =
            blocking(move || Ok(s.list().iter().map(|t| t.info(false)).collect())).await?;
        Ok(TemplateList {
            templates,
            projects_root: self.root().display().to_string(),
        })
    }

    pub async fn template(&self, name: &str) -> Result<TemplateInfo> {
        let s = self.sources();
        let n = name.to_string();
        blocking(move || Ok(s.resolve(&n)?.info(true))).await
    }

    pub async fn save_template(&self, req: SaveTemplate) -> Result<TemplateInfo> {
        let row = self.row(&req.workspace_id).await?;
        let s = self.sources();
        blocking(move || {
            Ok(s.save(
                Path::new(&row.path),
                req.name.trim(),
                req.description.as_deref(),
            )?
            .info(true))
        })
        .await
    }

    // ---- registry

    /// A row by id or exact name (case-insensitive).
    pub async fn row(&self, key: &str) -> Result<WorkspaceRow> {
        let k = key.trim().to_string();
        let found = self
            .store
            .call(move |db| {
                if let Some(r) = db.get_workspace(&k)? {
                    return Ok(Some(r));
                }
                let low = k.to_lowercase();
                Ok(db
                    .list_workspaces()?
                    .into_iter()
                    .find(|r| r.name.to_lowercase() == low))
            })
            .await?;
        found.ok_or_else(|| WorkspaceError::NotFound(format!("project `{key}` not found")))
    }

    /// Re-read the manifest: a changed name updates the registry (spec: projects, "Registry
    /// follows the manifest").
    async fn refresh(&self, mut row: WorkspaceRow) -> Result<(WorkspaceRow, &'static str)> {
        let p = row.path.clone();
        let m = blocking(move || Ok(Manifest::read(Path::new(&p)))).await?;
        let status = status_of(&row, &m);
        if let Ok(Some(m)) = &m
            && status == "ok"
            && m.name != row.name
        {
            let (id, name, now) = (row.id.clone(), m.name.clone(), self.now());
            self.store
                .call(move |db| db.set_workspace_name(&id, &name, &now))
                .await?;
            row.name = m.name.clone();
            self.emit("updated", &row.id);
        }
        Ok((row, status))
    }

    pub async fn list(&self) -> Result<Vec<Workspace>> {
        let rows = self.store.call(|db| db.list_workspaces()).await?;
        let mut out = Vec::new();
        for r in rows {
            let (r, s) = self.refresh(r).await?;
            out.push(wire(&r, s));
        }
        Ok(out)
    }

    pub async fn workspace(&self, key: &str) -> Result<Workspace> {
        let (r, s) = self.refresh(self.row(key).await?).await?;
        Ok(wire(&r, s))
    }

    fn check_location(&self, dir: &Path) -> Result<()> {
        if !dir.is_absolute() {
            return Err(WorkspaceError::Invalid(format!(
                "project folder `{}` must be an absolute path",
                dir.display()
            )));
        }
        for own in [&self.dirs.data, &self.dirs.config, &self.dirs.cache] {
            if dir.starts_with(own) {
                return Err(WorkspaceError::Invalid(format!(
                    "a project cannot live inside Little Helper's own folder {}",
                    own.display()
                )));
            }
        }
        Ok(())
    }

    /// Spec: projects, "Create a project".
    pub async fn create(&self, req: NewWorkspace) -> Result<CreatedWorkspace> {
        let name = lh_projects::manifest::check_name(&req.name)?;
        let location = match req
            .location
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(l) => expand(l, &self.dirs.home),
            None => self.root(),
        };
        let folder = match req
            .folder
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(f) if !f.contains('/') && f != "." && f != ".." => f.to_string(),
            Some(f) => return Err(WorkspaceError::Invalid(format!("bad folder name `{f}`"))),
            None => lh_projects::project::folder_name(&name),
        };
        let dir = location.join(&folder);
        self.check_location(&dir)?;
        let p = dir.display().to_string();
        if self
            .store
            .call(move |db| db.workspace_by_path(&p))
            .await?
            .is_some()
        {
            return Err(WorkspaceError::Conflict(format!(
                "{} is already a registered project",
                dir.display()
            )));
        }
        let spec = req.template.clone().unwrap_or_else(|| "general".into());
        let sources = self.sources();
        let template = blocking(move || Ok(sources.resolve(&spec)?)).await?;
        let id = uuid::Uuid::now_v7().to_string();
        let now = self.now();
        let today = self.time.now().date().to_string();
        // seed facts go to memory first, so the first commit already has them in .lh/memory/
        let scope = lh_projects::scope_of(&id);
        let mut seeded = Vec::new();
        for s in &template.seed {
            seeded.push(
                self.memory
                    .add(NewFact::manual(s, Kind::Fact).in_scope(&scope))
                    .await?,
            );
        }
        let (tid, vars, d2, t2, facts) = (
            id.clone(),
            req.variables.clone(),
            dir.clone(),
            template.clone(),
            seeded.clone(),
        );
        let made = blocking(move || {
            let c = lh_projects::project::create(lh_projects::project::CreateSpec {
                template: &t2,
                id: tid,
                name,
                dir: d2.clone(),
                variables: vars,
                now,
                today,
                git: true,
                facts,
            })?;
            let path = d2.canonicalize().unwrap_or(d2);
            Ok((c, path))
        })
        .await;
        let (created, path) = match made {
            Ok(x) => x,
            Err(e) => {
                for f in seeded {
                    let _ = self.memory.erase(&f.id).await;
                }
                return Err(e);
            }
        };
        let commands = template.def.post_create.clone();
        let row = WorkspaceRow {
            id: id.clone(),
            name: created.manifest.name.clone(),
            path: path.display().to_string(),
            template: created.manifest.template.clone(),
            created_at: created.manifest.created.clone(),
            updated_at: created.manifest.created.clone(),
            last_opened_at: None,
            post_create: if req.approve_post_create {
                Vec::new()
            } else {
                commands.clone()
            },
        };
        let r2 = row.clone();
        self.store.call(move |db| db.insert_workspace(&r2)).await?;
        let ran = if req.approve_post_create && !commands.is_empty() {
            let p = path.clone();
            blocking(move || Ok(lh_projects::project::run_post_create(&p, &commands))).await?
        } else {
            Vec::new()
        };
        self.export_memory(&id).await?;
        self.emit("created", &id);
        Ok(CreatedWorkspace {
            workspace: wire(&row, "ok"),
            files: created.files,
            committed: created.committed,
            post_create: row.post_create.clone(),
            ran,
        })
    }

    /// Spec: projects, "Adopt an existing folder".
    pub async fn adopt(&self, req: AdoptRequest) -> Result<AdoptPlan> {
        let raw = expand(req.path.trim(), &self.dirs.home);
        if !raw.is_absolute() {
            return Err(WorkspaceError::Invalid(format!(
                "`{}` must be an absolute path",
                req.path
            )));
        }
        let dir = raw
            .canonicalize()
            .map_err(|_| WorkspaceError::NotFound(format!("{} is not a folder", raw.display())))?;
        self.check_location(&dir)?;
        let p = dir.display().to_string();
        if self
            .store
            .call(move |db| db.workspace_by_path(&p))
            .await?
            .is_some()
        {
            return Err(WorkspaceError::Conflict(format!(
                "{} is already a registered project",
                dir.display()
            )));
        }
        let (d2, name, new_id, now) = (
            dir.clone(),
            req.name.clone(),
            uuid::Uuid::now_v7().to_string(),
            self.now(),
        );
        let (plan, facts) = blocking(move || {
            let plan = lh_projects::project::plan_adopt(
                &d2,
                name.as_deref().map(str::trim).filter(|s| !s.is_empty()),
                &new_id,
                &now,
            )?;
            let facts = lh_projects::project::read_memory(&d2, &plan.manifest.id)?;
            Ok((plan, facts))
        })
        .await?;
        let id = plan.manifest.id.clone();
        let i2 = id.clone();
        if let Some(other) = self.store.call(move |db| db.get_workspace(&i2)).await? {
            return Err(WorkspaceError::Conflict(format!(
                "project id {id} is already registered for {}",
                other.path
            )));
        }
        let to_import = self.memory.count_missing(facts.clone()).await?;
        let mut out = AdoptPlan {
            path: dir.display().to_string(),
            name: plan.manifest.name.clone(),
            existing: plan.existing,
            git_repo: plan.git_repo,
            writes: plan.writes.clone(),
            facts_to_import: to_import,
            workspace: None,
        };
        if !req.confirm {
            return Ok(out);
        }
        let p2 = plan.clone();
        blocking(move || Ok(lh_projects::project::adopt(&p2)?)).await?;
        self.memory.import_missing(facts).await?;
        let now = self.now();
        let row = WorkspaceRow {
            id: id.clone(),
            name: plan.manifest.name.clone(),
            path: out.path.clone(),
            template: plan.manifest.template.clone(),
            created_at: now.clone(),
            updated_at: now,
            last_opened_at: None,
            post_create: Vec::new(),
        };
        let r2 = row.clone();
        self.store.call(move |db| db.insert_workspace(&r2)).await?;
        self.export_memory(&id).await?;
        self.emit("created", &id);
        out.workspace = Some(wire(&row, "ok"));
        Ok(out)
    }

    /// Spec: projects, "Registry follows the manifest" (rename).
    pub async fn rename(&self, key: &str, name: &str) -> Result<Workspace> {
        let row = self.row(key).await?;
        let (p, n) = (row.path.clone(), name.to_string());
        let id = row.id.clone();
        let m = blocking(move || {
            let m = Manifest::read(Path::new(&p))?;
            match m {
                Some(m) if m.id == id => Ok(lh_projects::project::rename(Path::new(&p), &n)?),
                _ => Err(WorkspaceError::Conflict(format!(
                    "{p} has no .lh/project.yaml of this project; fix the folder or remove it from the list"
                ))),
            }
        })
        .await?;
        let (id, nm, now) = (row.id.clone(), m.name.clone(), self.now());
        self.store
            .call(move |db| db.set_workspace_name(&id, &nm, &now))
            .await?;
        self.emit("updated", &row.id);
        self.workspace(&row.id).await
    }

    /// Remove from the registry; files are never deleted.
    /// `DELETE /v1/workspaces/{id}[?forget_memory=true]`: the project leaves the list (its
    /// folder and files stay). With `forget_memory` its memory facts are erased too, every
    /// version (change project-rm-memory); returns the id and how many facts were erased. The
    /// project goes first, so the memory export never rewrites the folder's `.lh/memory/`.
    pub async fn remove(&self, key: &str, forget_memory: bool) -> Result<(String, usize)> {
        let row = self.row(key).await?;
        let id = row.id.clone();
        self.store.call(move |db| db.delete_workspace(&id)).await?;
        self.emit("removed", &row.id);
        let mut erased = 0;
        if forget_memory {
            let facts = self
                .memory
                .list(Filter {
                    scopes: Some(vec![lh_projects::scope_of(&row.id)]),
                    include_history: true,
                    ..Filter::default()
                })
                .await?;
            let mut gone = std::collections::HashSet::new();
            for f in facts {
                if gone.contains(&f.id) {
                    continue;
                }
                let chain = self.memory.history(&f.id).await?;
                match self.memory.erase(&f.id).await {
                    Ok(()) => erased += 1,
                    Err(crate::memory::MemoryError::NotFound(_)) => {}
                    Err(e) => return Err(e.into()),
                }
                gone.extend(chain.into_iter().map(|c| c.id));
            }
            tracing::info!(facts = erased, "workspace removed with its memory");
        }
        Ok((row.id, erased))
    }

    pub async fn open(&self, key: &str) -> Result<Workspace> {
        let row = self.row(key).await?;
        let (id, now) = (row.id.clone(), self.now());
        self.store
            .call(move |db| db.set_workspace_opened(&id, &now))
            .await?;
        self.emit("updated", &row.id);
        self.workspace(&row.id).await
    }

    /// Spec: projects, "Post-create approval".
    pub async fn post_create(&self, key: &str, approve: bool) -> Result<PostCreateResult> {
        let row = self.row(key).await?;
        let id = row.id.clone();
        self.store
            .call(move |db| db.set_workspace_post_create(&id, &[]))
            .await?;
        let ran = if approve && !row.post_create.is_empty() {
            let (p, cmds) = (row.path.clone(), row.post_create.clone());
            blocking(move || Ok(lh_projects::project::run_post_create(Path::new(&p), &cmds)))
                .await?
        } else {
            Vec::new()
        };
        self.emit("updated", &row.id);
        Ok(PostCreateResult { ran })
    }

    /// Spec: workspace-links, "Link outcomes to a project".
    pub async fn link(
        &self,
        key: &str,
        project_id: &str,
        linked: bool,
    ) -> Result<serde_json::Value> {
        let row = self.row(key).await?;
        let (wid, pid, now) = (row.id.clone(), project_id.to_string(), self.now());
        let ok = self
            .store
            .call(move |db| {
                if db.get_project(&pid)?.is_none() {
                    return Ok(None);
                }
                if linked {
                    db.link_outcome(&wid, &pid, &now)?;
                    Ok(Some(true))
                } else {
                    Ok(Some(db.unlink_outcome(&wid, &pid)?))
                }
            })
            .await?;
        match ok {
            None => Err(WorkspaceError::NotFound(format!(
                "task project {project_id} not found"
            ))),
            Some(_) => {
                self.emit("updated", &row.id);
                Ok(serde_json::json!({
                    "workspace_id": row.id,
                    "project_id": project_id,
                    "linked": linked,
                }))
            }
        }
    }

    /// `GET /v1/workspaces/{id}`.
    pub async fn detail(&self, key: &str) -> Result<WorkspaceDetail> {
        let (row, status) = self.refresh(self.row(key).await?).await?;
        let p = row.path.clone();
        let (git, manifest, agents) = blocking(move || {
            let d = Path::new(&p);
            Ok((
                lh_projects::git::status(d),
                Manifest::read(d).ok().flatten(),
                lh_projects::project::agents_summary(d, 2048),
            ))
        })
        .await?;
        let scope = lh_projects::scope_of(&row.id);
        let facts = self
            .memory
            .list(Filter {
                scopes: Some(vec![scope]),
                ..Filter::default()
            })
            .await?
            .into_iter()
            .map(crate::memory::wire)
            .collect();
        let wid = row.id.clone();
        let (outcomes, goals, threads) = self
            .store
            .call(move |db| {
                let ids = db.workspace_outcomes(&wid)?;
                let mut outcomes = Vec::new();
                for id in &ids {
                    if let Some(p) = db.get_project(id)? {
                        let open_actions = db
                            .project_tasks(id)?
                            .into_iter()
                            .filter(|i| matches!(i.status.as_str(), "next" | "waiting"))
                            .collect();
                        outcomes.push(LinkedOutcome {
                            project: p,
                            open_actions,
                        });
                    }
                }
                let goals = db
                    .list_goals(None)?
                    .into_iter()
                    .filter(|g| g.project_ids.iter().any(|p| ids.contains(p)))
                    .map(|g| LinkedGoal {
                        id: g.id,
                        title: g.title,
                        status: g.status,
                    })
                    .collect();
                let threads = db.workspace_threads(&wid, DETAIL_THREADS)?;
                Ok((outcomes, goals, threads))
            })
            .await?;
        let (policy, skills) = match manifest.filter(|m| m.id == row.id) {
            Some(m) => (
                WorkspacePolicy {
                    privacy: m.policy.privacy,
                    default_model: m.policy.default_model,
                },
                m.skills,
            ),
            None => (WorkspacePolicy::default(), Vec::new()),
        };
        Ok(WorkspaceDetail {
            workspace: wire(&row, status),
            policy,
            skills,
            git,
            agents_md: agents,
            facts,
            outcomes,
            goals,
            threads,
            post_create: row.post_create.clone(),
        })
    }

    // ---- project memory (spec: project-memory, "Project memory files")

    /// Write `.lh/memory/` of one project (only when its manifest has this id).
    pub async fn export_memory(&self, key: &str) -> Result<MemoryExported> {
        let row = self.row(key).await?;
        let scope = lh_projects::scope_of(&row.id);
        let facts = self
            .memory
            .list(Filter {
                scopes: Some(vec![scope]),
                include_history: true,
                ..Filter::default()
            })
            .await?;
        let (p, id) = (row.path.clone(), row.id.clone());
        blocking(move || {
            let d = Path::new(&p);
            match Manifest::read(d) {
                Ok(Some(m)) if m.id == id => {}
                _ => {
                    return Err(WorkspaceError::Conflict(format!(
                        "{p} has no .lh/project.yaml of this project; memory not written"
                    )));
                }
            }
            let (ex, changed) = lh_projects::project::write_memory(d, &id, &facts)?;
            Ok(MemoryExported {
                facts: ex.fact_count,
                private_excluded: ex.private_excluded,
                changed,
            })
        })
        .await
    }

    /// Export every registered project whose folder is in place.
    pub async fn export_all(&self) {
        let rows = match self.store.call(|db| db.list_workspaces()).await {
            Ok(r) => r,
            Err(e) => {
                tracing::warn!("project memory export: {e}");
                return;
            }
        };
        for r in rows {
            if !Path::new(&r.path).is_dir() {
                continue;
            }
            if let Err(e) = self.export_memory(&r.id).await {
                tracing::warn!(project = %r.id, "project memory export: {e}");
            }
        }
    }

    /// Follow memory writes and export project memory after [`EXPORT_DEBOUNCE`].
    pub fn spawn(self: &Arc<Self>) {
        let me = Arc::downgrade(self);
        let mut rx = self.memory.versions();
        tokio::spawn(async move {
            loop {
                if rx.changed().await.is_err() {
                    return;
                }
                tokio::time::sleep(EXPORT_DEBOUNCE).await;
                rx.borrow_and_update();
                let Some(w) = me.upgrade() else { return };
                w.export_all().await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(path: &str) -> WorkspaceRow {
        WorkspaceRow {
            id: "a".into(),
            name: "n".into(),
            path: path.into(),
            template: None,
            created_at: "t".into(),
            updated_at: "t".into(),
            last_opened_at: None,
            post_create: vec![],
        }
    }

    #[test]
    fn statuses() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().display().to_string();
        let ok = Ok(Some(Manifest::new("a", "n", None, "t")));
        let other = Ok(Some(Manifest::new("b", "n", None, "t")));
        assert_eq!(status_of(&row(&p), &ok), "ok");
        assert_eq!(status_of(&row(&p), &other), "mismatch");
        assert_eq!(status_of(&row("/nonexistent/x"), &Ok(None)), "missing");
    }
}
