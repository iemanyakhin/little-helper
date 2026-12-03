//! `diagram_data` (spec: chat-diagrams, "Diagram data tool"): Gantt or mind map data of a
//! task project or a goal, computed by code ([`crate::diagrams`]), with a ready Mermaid
//! source. Risk `read`; titles come from the user's lists (captured texts), so the output is
//! marked untrusted like `tasks_list`.

use std::sync::Arc;

use futures::future::BoxFuture;
use lh_proto::goals::Goal;
use lh_proto::{Project, Risk, TaskItem};
use serde_json::{Value, json};

use super::{Tool, ToolCtx};
use crate::diagrams::{self, ProjectItems};
use crate::goals::Goals;
use crate::tasks::Tasks;

pub struct DiagramData {
    pub tasks: Arc<Tasks>,
    pub goals: Arc<Goals>,
}

fn s(args: &Value, k: &str) -> Option<String> {
    args.get(k)
        .and_then(Value::as_str)
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

impl DiagramData {
    /// A project by id, else an open (not dropped) one by outcome: exact (any case), else the
    /// only one containing the words.
    async fn project(&self, key: &str) -> Result<Project, String> {
        if let Ok(p) = self.tasks.get_project(key).await {
            return Ok(p);
        }
        let all = self
            .tasks
            .projects("all")
            .await
            .map_err(|e| e.to_string())?;
        let low = key.to_lowercase();
        let open: Vec<&Project> = all.iter().filter(|p| p.status != "dropped").collect();
        if let Some(p) = open.iter().find(|p| p.outcome.to_lowercase() == low) {
            return Ok((*p).clone());
        }
        let hits: Vec<&&Project> = open
            .iter()
            .filter(|p| p.outcome.to_lowercase().contains(&low))
            .collect();
        match hits.as_slice() {
            [one] => Ok((**one).clone()),
            [] => Err(format!("no project «{key}»")),
            many => Err(format!(
                "several projects match «{key}»: {}; pass the id",
                many.iter()
                    .map(|p| format!("{} ({})", p.outcome, p.id))
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }

    async fn items(&self, project_id: &str) -> Result<Vec<TaskItem>, String> {
        Ok(self
            .tasks
            .project(project_id)
            .await
            .map_err(|e| e.to_string())?
            .items)
    }

    /// Goals that link the project (none when goals are off).
    async fn goals_of(&self, project_id: &str) -> Vec<Goal> {
        if !self.goals.enabled() {
            return Vec::new();
        }
        match self.goals.list("all").await {
            Ok(l) => l
                .goals
                .into_iter()
                .map(|g| g.goal)
                .filter(|g| g.project_ids.iter().any(|p| p == project_id))
                .collect(),
            Err(e) => {
                tracing::warn!("diagram_data: goals not read: {e}");
                Vec::new()
            }
        }
    }
}

impl Tool for DiagramData {
    fn name(&self) -> &str {
        "diagram_data"
    }

    fn description(&self) -> &str {
        "Data for a diagram of a task project or a goal, computed by code: kind gantt (task bars with start, inclusive end and status done/active/waiting/overdue/planned, milestones for goal targets and key results) or mindmap (a tree). The result includes `mermaid`, a ready Mermaid source: answer with it in a ```mermaid block, optionally shortening labels, and never change or invent dates or numbers. Pass project (id or outcome; default the thread's project) or goal (id or title)."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "kind": {"type": "string", "enum": ["gantt", "mindmap"]},
                "project": {"type": "string", "description": "Task project id or outcome."},
                "goal": {"type": "string", "description": "Goal id or title."}
            },
            "required": ["kind"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn untrusted_output(&self) -> bool {
        true
    }

    fn call<'a>(&'a self, args: Value, ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let kind = s(&args, "kind").unwrap_or_default();
            let now = self.tasks.now();
            let today = now.date();
            let zone = now.time_zone().clone();
            let lang = ctx.lang;
            let (project, goal) = (s(&args, "project"), s(&args, "goal"));
            if project.is_some() && goal.is_some() {
                return Err("pass either `project` or `goal`, not both".into());
            }
            if let Some(key) = goal {
                if !self.goals.enabled() {
                    return Err("goals are turned off (module productivity, part goals)".into());
                }
                let g = self.goals.resolve_sync(&key).map_err(|e| e.to_string())?;
                let d = self.goals.detail(&g.id).await.map_err(|e| e.to_string())?;
                let mut loaded = Vec::new();
                for p in &d.projects {
                    loaded.push((p.clone(), self.items(&p.id).await?));
                }
                let views: Vec<ProjectItems<'_>> = loaded
                    .iter()
                    .map(|(p, items)| ProjectItems { project: p, items })
                    .collect();
                let v = match kind.as_str() {
                    "gantt" => json!(diagrams::goal_gantt(&d, &views, today, &zone, lang)),
                    _ => json!(diagrams::goal_mindmap(&d, &views, lang)),
                };
                return Ok(v.to_string());
            }
            let key = project
                .or_else(|| ctx.project_id.clone())
                .ok_or_else(|| "name the project or the goal (`project` or `goal`)".to_string())?;
            let p = self.project(&key).await?;
            let items = self.items(&p.id).await?;
            let goals = self.goals_of(&p.id).await;
            let view = ProjectItems {
                project: &p,
                items: &items,
            };
            let v = match kind.as_str() {
                "gantt" => json!(diagrams::project_gantt(&view, &goals, today, &zone, lang)),
                _ => json!(diagrams::project_mindmap(&view, &goals, lang)),
            };
            Ok(v.to_string())
        })
    }
}
