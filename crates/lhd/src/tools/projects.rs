//! `project_list` (read) and `project_create` (write) (spec: projects, "Project tools"). The
//! approval card of `project_create` shows the name, template, folder and the post-create
//! commands; approving the call approves them. Not module-scoped: projects are core.

use std::collections::BTreeMap;
use std::sync::Arc;

use futures::future::BoxFuture;
use lh_core::tr;
use lh_proto::Risk;
use lh_proto::workspaces::NewWorkspace;
use serde_json::{Value, json};

use super::{Tool, ToolCtx};
use crate::workspaces::Workspaces;

pub struct ProjectList(pub Arc<Workspaces>);

impl Tool for ProjectList {
    fn name(&self) -> &str {
        "project_list"
    }

    fn description(&self) -> &str {
        "List the user's projects (folders with .lh/project.yaml: code, documents, research): id, name, folder path, template and status (ok, missing, mismatch)."
    }

    fn parameters(&self) -> Value {
        json!({"type": "object", "properties": {}, "additionalProperties": false})
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn call<'a>(
        &'a self,
        _args: Value,
        _ctx: &'a ToolCtx,
    ) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let list = self.0.list().await.map_err(|e| e.to_string())?;
            let v: Vec<Value> = list
                .into_iter()
                .map(|w| {
                    json!({"id": w.id, "name": w.name, "path": w.path, "template": w.template, "status": w.status})
                })
                .collect();
            Ok(json!({"projects": v}).to_string())
        })
    }
}

pub struct ProjectCreate(pub Arc<Workspaces>);

fn req(args: &Value) -> NewWorkspace {
    let s = |k: &str| {
        args.get(k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let variables: BTreeMap<String, String> = args
        .get("variables")
        .and_then(Value::as_object)
        .map(|o| {
            o.iter()
                .filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string())))
                .collect()
        })
        .unwrap_or_default();
    NewWorkspace {
        name: s("name").unwrap_or_default(),
        template: s("template"),
        location: s("location"),
        folder: None,
        variables,
        approve_post_create: true,
    }
}

impl Tool for ProjectCreate {
    fn name(&self) -> &str {
        "project_create"
    }

    fn description(&self) -> &str {
        "Create a new project folder from a template when the user asks («сделай проект … по шаблону Документы»); the user approves it first. template: general (default), code (with OpenSpec), documents (inbox/ and out/), research (sources/, notes/, report.md), a saved template name, a folder path or a git URL. location: parent folder; omit it to use the user's projects folder. variables: template variables by name. Returns the project id and folder."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "name": {"type": "string", "description": "Project name in the user's words."},
                "template": {"type": "string"},
                "location": {"type": "string", "description": "Parent folder (absolute or ~/…)."},
                "variables": {"type": "object", "additionalProperties": {"type": "string"}}
            },
            "required": ["name"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Write
    }

    fn prepare(&self, args: &Value) -> Result<Option<String>, String> {
        self.prepare_in(args, &ToolCtx::default())
    }

    fn prepare_in(&self, args: &Value, ctx: &ToolCtx) -> Result<Option<String>, String> {
        let lang = ctx.lang;
        let r = req(args);
        let name = lh_projects::manifest::check_name(&r.name).map_err(|e| e.to_string())?;
        let spec = r.template.clone().unwrap_or_else(|| "general".into());
        let sources = self.0.sources();
        // only names and paths are checked synchronously; a git URL is cloned at call time
        let t = if lh_projects::sources::is_git_url(&spec) {
            None
        } else {
            Some(sources.resolve(&spec).map_err(|e| e.to_string())?)
        };
        let location = match &r.location {
            Some(l) => lh_projects::sources::expand(l, &sources.home),
            None => self.0.root(),
        };
        let dir = location.join(lh_projects::project::folder_name(&name));
        if dir.exists()
            && std::fs::read_dir(&dir)
                .map(|mut d| d.next().is_some())
                .unwrap_or(true)
        {
            return Err(format!("{} already exists and is not empty", dir.display()));
        }
        if let Some(t) = &t {
            let mut builtins = BTreeMap::new();
            for k in lh_projects::template::BUILTIN_VARS {
                builtins.insert(k.to_string(), String::new());
            }
            t.resolve_vars(&r.variables, &builtins)
                .map_err(|e| e.to_string())?;
        }
        let mut out = vec![tr!(
            lang,
            "approval.project_create",
            name = name,
            template = spec,
            path = dir.display().to_string()
        )];
        let cmds = t.map(|t| t.def.post_create).unwrap_or_default();
        if !cmds.is_empty() {
            out.push(tr!(
                lang,
                "approval.project_post_create",
                list = cmds.join("; ")
            ));
        } else if lh_projects::sources::is_git_url(&spec) {
            out.push(lh_core::i18n::t(lang, "approval.project_git_template").to_string());
        }
        Ok(Some(out.join("\n")))
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let mut r = req(&args);
            // a git template's commands were not shown before approval: keep them pending
            if r.template
                .as_deref()
                .is_some_and(lh_projects::sources::is_git_url)
            {
                r.approve_post_create = false;
            }
            let c = self.0.create(r).await.map_err(|e| e.to_string())?;
            Ok(json!({
                "id": c.workspace.id,
                "name": c.workspace.name,
                "path": c.workspace.path,
                "committed": c.committed,
                "post_create_pending": c.post_create,
                "ran": c.ran.iter().map(|r| json!({"command": r.command, "ok": r.ok})).collect::<Vec<_>>(),
            })
            .to_string())
        })
    }
}
