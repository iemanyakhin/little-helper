//! `skill_read` (read): load a skill's instructions or one of its files (spec: skills-registry,
//! "Skills in the agent loop"). Skills are files the user installed on purpose, so their text is
//! instructions, not an untrusted data block; their scripts run only through the shell tool and
//! its approvals.

use std::path::PathBuf;
use std::sync::Arc;

use futures::future::BoxFuture;
use lh_proto::Risk;
use serde_json::{Value, json};

use super::{Tool, ToolCtx};
use crate::skills::Skills;

pub struct SkillRead(pub Arc<Skills>);

impl Tool for SkillRead {
    fn name(&self) -> &str {
        "skill_read"
    }

    fn description(&self) -> &str {
        "Load a skill listed under «Skills» in the system prompt: without `file` returns its instructions (SKILL.md) and the list of its files; with `file` (a relative path from that list, such as references/guide.md) returns that file."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "name": {"type": "string", "description": "Skill name"},
                "file": {"type": "string", "description": "Relative path of a file of the skill"}
            },
            "required": ["name"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn call<'a>(&'a self, args: Value, ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let name = args["name"].as_str().unwrap_or("").trim().to_string();
            let file = args
                .get("file")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|f| !f.is_empty() && *f != "SKILL.md")
                .map(str::to_string);
            let project: Option<PathBuf> = match &ctx.workspace_id {
                Some(w) => self.0.project_dir_of(w).await,
                None => None,
            };
            let skills = self.0.clone();
            tokio::task::spawn_blocking(move || {
                let (s, scope) = skills
                    .find(&name, project.as_deref())
                    .map_err(|e| e.to_string())?;
                match file {
                    Some(f) => s.read_file(&f).map_err(|e| e.to_string()),
                    None => Ok(format!(
                        "Skill `{}` ({scope}), folder {}\nFiles: {}\n\n{}",
                        s.name(),
                        s.dir.display(),
                        s.files.join(", "),
                        s.body
                    )),
                }
            })
            .await
            .map_err(|e| format!("skill_read failed: {e}"))?
        })
    }
}
