//! Agent memory tools (spec: memory-facts, "Agent memory tools"; design §7): `memory_remember`
//! and `memory_forget`, both risk `write`. After an explicit «запомни»/«забудь» they run
//! without a card and report «Запомнил: … · Отменить» (change undoable-actions); otherwise a
//! remembered fact becomes a suggestion and forgetting asks, the card showing the exact text. Neither can erase. `memory_search` (risk `read`; spec:
//! memory-retrieval, "Search tool") looks facts up, with history on request.

use lh_core::tr;
use std::sync::Arc;

use futures::future::BoxFuture;
use lh_memory::people::Directory;
use lh_memory::search::SearchOptions;
use lh_memory::{Filter, Kind, NewFact, Source, extract};
use lh_proto::Risk;
use serde_json::{Value, json};

use super::{Tool, ToolCtx};
use crate::memory::{Memory, parse_kind};

fn text_arg(args: &Value) -> Result<String, String> {
    let t = args
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if t.is_empty() {
        return Err("`text` must not be empty".into());
    }
    let n = t.chars().count();
    if n > lh_memory::MAX_TEXT_CHARS {
        return Err(format!(
            "`text` has {n} characters; the limit is {}",
            lh_memory::MAX_TEXT_CHARS
        ));
    }
    Ok(t)
}

/// The scope a `memory_remember` call stores into (spec: project-memory, "Project memory
/// scope"): `project` needs a thread linked to a project.
fn scope_arg(args: &Value, ctx: &ToolCtx) -> Result<String, String> {
    match args.get("scope").and_then(Value::as_str).unwrap_or("user") {
        "user" => Ok(lh_memory::USER_SCOPE.into()),
        "project" => match &ctx.workspace_id {
            Some(id) => Ok(lh_projects::scope_of(id)),
            None => Err(
                "scope `project` needs a conversation linked to a project; this one is not (use scope user)"
                    .into(),
            ),
        },
        other => Err(format!("unknown scope `{other}` (user or project)")),
    }
}

fn entities_arg(args: &Value) -> Vec<String> {
    args.get("entities")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

/// Where a remembered fact goes (spec: memory-facts, "Facts about other people are person
/// facts"): a fact about the user keeps its kind, entities and scope; a fact about other
/// people is a private `person` fact in the user scope (never in project memory, whose files
/// go to the project's git), linked to the person when exactly one is named.
struct Plan {
    kind: Kind,
    entities: Vec<String>,
    scope: String,
    /// `Some` for a fact about other people (the persons named, maybe none).
    persons: Option<Vec<String>>,
    /// The one person the fact is linked to.
    person: Option<String>,
}

fn plan(dir: &Directory, kind: Kind, text: &str, entities: &[String], scope: String) -> Plan {
    match extract::third_person(dir, kind, text, entities) {
        None => Plan {
            kind,
            entities: entities.to_vec(),
            scope,
            persons: None,
            person: None,
        },
        Some(persons) => {
            let person = match persons.as_slice() {
                [p] => Some(p.clone()),
                _ => None,
            };
            let mut e = person
                .as_deref()
                .map(|p| extract::person_entities(dir, p))
                .unwrap_or_default();
            e.extend(entities.iter().cloned());
            Plan {
                kind: Kind::Person,
                entities: lh_memory::normalize_entities(&e),
                scope: lh_memory::USER_SCOPE.into(),
                persons: Some(persons),
                person,
            }
        }
    }
}

/// `memory_remember {text, kind?, entities?}`.
pub struct Remember {
    memory: Arc<Memory>,
}

impl Remember {
    pub fn new(memory: Arc<Memory>) -> Remember {
        Remember { memory }
    }
}

impl Tool for Remember {
    fn name(&self) -> &str {
        "memory_remember"
    }

    fn description(&self) -> &str {
        "Save one durable fact about the user to long-term memory. Use it when the user asks you to remember something (stored at once, the user can undo it), or states a lasting preference, rule or fact about themselves (then it becomes a suggestion the user confirms). Write the fact as one short sentence in the user's language, without a subject (\"Не пьёт кофе\", \"Prefers dark mode\"). Returns {fact_id, text}."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "text": {"type": "string", "description": "The fact, one short sentence (at most 500 characters)."},
                "kind": {"type": "string", "enum": ["preference", "fact", "person", "rule", "other"], "description": "Default: fact."},
                "entities": {"type": "array", "items": {"type": "string"}, "description": "Short names of what the fact is about (a person, a city, a project)."},
                "scope": {"type": "string", "enum": ["user", "project"], "description": "user (default): about the user, seen everywhere. project: about the project this conversation is linked to (its files, rules, decisions); seen only in that project."}
            },
            "required": ["text"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Write
    }

    /// No card (ux-research §6.2 group B): an explicit «запомни» is stored at once with
    /// «Отменить»; otherwise the fact becomes a suggestion in «Предложено запомнить». Only a
    /// project-scope fact the user did not ask for still asks (suggestions are user-scope).
    fn without_asking(&self, args: &Value, ctx: &ToolCtx) -> bool {
        crate::undo::explicit_memory_request(&ctx.user_text, false)
            || args.get("scope").and_then(Value::as_str) != Some("project")
    }

    fn prepare(&self, args: &Value) -> Result<Option<String>, String> {
        self.prepare_in(args, &ToolCtx::default())
    }

    fn prepare_in(&self, args: &Value, ctx: &ToolCtx) -> Result<Option<String>, String> {
        let lang = ctx.lang;
        let text = text_arg(args)?;
        let kind =
            parse_kind(args.get("kind").and_then(Value::as_str)).map_err(|e| e.to_string())?;
        let ents = lh_memory::normalize_entities(&entities_arg(args));
        let scope = scope_arg(args, ctx)?;
        let dir = Directory::new(self.memory.graph().entities().map_err(|e| e.to_string())?);
        let planned = plan(&dir, kind, &text, &ents, scope);
        let mut d = format!(
            "{}\n{}",
            tr!(lang, "approval.remember", text = text),
            tr!(lang, "approval.remember_kind", kind = planned.kind.as_str())
        );
        let scope = planned.scope.clone();
        match planned.person.as_deref().and_then(|p| dir.get(p)) {
            Some(p) => d.push_str(&tr!(lang, "approval.remember_person", name = p.name)),
            None if planned.persons.is_some() => {
                d.push_str(&tr!(lang, "approval.remember_people"));
            }
            None => {}
        }
        if scope != lh_memory::USER_SCOPE {
            d.push_str(&tr!(
                lang,
                "approval.remember_project",
                name = ctx.workspace_name.as_deref().unwrap_or(&scope)
            ));
        }
        if !ents.is_empty() {
            d.push_str(&tr!(
                lang,
                "approval.remember_about",
                list = ents.join(", ")
            ));
        }
        Ok(Some(d))
    }

    fn call<'a>(&'a self, args: Value, ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let text = text_arg(&args)?;
            let kind =
                parse_kind(args.get("kind").and_then(Value::as_str)).map_err(|e| e.to_string())?;
            let asked_scope = scope_arg(&args, ctx)?;
            let dir = self.memory.directory().await.map_err(|e| e.to_string())?;
            let p = plan(&dir, kind, &text, &entities_arg(&args), asked_scope.clone());
            // the same fact again: nothing new is stored (fix-acceptance-2026-12-03)
            let current = self
                .memory
                .list(Filter::default())
                .await
                .map_err(|e| e.to_string())?;
            let scopes = [asked_scope.as_str(), lh_memory::USER_SCOPE];
            let persons = p.persons.clone().unwrap_or_default();
            if let Some(f) = extract::duplicate_of(&dir, &current, &scopes, &persons, &text) {
                // a private fact's text never goes to a cloud model; the user's words do
                let shown = if f.private && !ctx.model_local {
                    text.clone()
                } else {
                    f.text.clone()
                };
                ctx.done
                    .push(tr!(ctx.lang, "done.remember_dup", text = shown), None);
                return Ok(json!({
                    "already_remembered": true,
                    "fact_id": f.id,
                    "text": shown,
                    "message": format!(
                        "Already remembered as fact {}; nothing new was stored. Tell the user so, e.g. «уже помню: {shown}».",
                        f.id
                    ),
                })
                .to_string());
            }
            let private = p.persons.is_some() || extract::sensitive(&text);
            let person = p.person.clone();
            let explicit = crate::undo::explicit_memory_request(&ctx.user_text, false);
            if !explicit && p.scope == lh_memory::USER_SCOPE {
                // not asked for: a suggestion the user confirms in Memory
                let c = self
                    .memory
                    .propose(
                        vec![extract::Draft {
                            text: text.clone(),
                            kind: p.kind,
                            entities: p.entities.clone(),
                            private,
                            replaces: None,
                        }],
                        &ctx.thread_id,
                        ctx.event_seq,
                    )
                    .await
                    .map_err(|e| e.to_string())?
                    .pop()
                    .ok_or("the suggestion was not stored")?;
                ctx.done.push(
                    tr!(ctx.lang, "done.remember_suggested", text = text),
                    Some(crate::undo::UndoOp::CandidateReject { id: c.id.clone() }),
                );
                return Ok(json!({
                    "suggested": true,
                    "candidate_id": c.id,
                    "text": text,
                    "message": "The user did not ask to remember this, so it was saved as a suggestion: the user confirms it in Memory → «Предложено запомнить». Tell the user so in one short sentence.",
                })
                .to_string());
            }
            let f = NewFact {
                text,
                kind: p.kind,
                entities: p.entities,
                source: Source::Thread {
                    thread_id: ctx.thread_id.clone(),
                    seq: ctx.event_seq,
                },
                // The user approved this exact text.
                confidence: 1.0,
                private,
                pinned: false,
                scope: p.scope,
            };
            let fact = self.memory.add(f).await.map_err(|e| e.to_string())?;
            ctx.done.push(
                tr!(ctx.lang, "done.remember", text = fact.text),
                Some(crate::undo::UndoOp::FactErase {
                    id: fact.id.clone(),
                }),
            );
            let mut out = json!({"fact_id": fact.id, "text": fact.text});
            if let Some(e) = person.as_deref().and_then(|id| dir.get(id)) {
                out["person"] = json!({"id": e.id, "name": e.name});
                out["private"] = json!(true);
            } else if fact.private {
                out["private"] = json!(true);
            }
            Ok(out.to_string())
        })
    }
}

/// `memory_forget {fact_id}`: ends the fact's validity; its history stays.
pub struct Forget {
    memory: Arc<Memory>,
}

impl Forget {
    pub fn new(memory: Arc<Memory>) -> Forget {
        Forget { memory }
    }
}

impl Tool for Forget {
    fn name(&self) -> &str {
        "memory_forget"
    }

    fn description(&self) -> &str {
        "Stop remembering one fact (when the user said to forget it, at once with undo; otherwise the user approves it first). The fact is no longer current but stays in the history. Use the fact id from a memory_remember result or from memory shown to you."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "fact_id": {"type": "string"}
            },
            "required": ["fact_id"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Write
    }

    /// No card when the user said «забудь» (group B); the fact can be brought back.
    fn without_asking(&self, _args: &Value, ctx: &ToolCtx) -> bool {
        crate::undo::explicit_memory_request(&ctx.user_text, true)
    }

    fn prepare(&self, args: &Value) -> Result<Option<String>, String> {
        self.prepare_in(args, &ToolCtx::default())
    }

    fn prepare_in(&self, args: &Value, ctx: &ToolCtx) -> Result<Option<String>, String> {
        let id = args["fact_id"].as_str().unwrap_or("");
        match self.memory.get_now(id).map_err(|e| e.to_string())? {
            Some(f) if f.is_current() => Ok(Some(tr!(ctx.lang, "approval.forget", text = f.text))),
            Some(_) => Err(format!("fact {id} is not current")),
            None => Err(format!("fact {id} not found")),
        }
    }

    fn call<'a>(&'a self, args: Value, ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let id = args["fact_id"].as_str().unwrap_or("");
            let before = self.memory.get(id).await.map_err(|e| e.to_string())?;
            let f = self.memory.forget(id).await.map_err(|e| e.to_string())?;
            // a private fact's text never goes to a cloud model, but the line is for the user
            ctx.done.push(
                tr!(ctx.lang, "done.forget", text = f.text),
                Some(crate::undo::UndoOp::FactRestore {
                    fact: Box::new(before),
                }),
            );
            Ok(json!({"forgotten": f.id, "text": f.text}).to_string())
        })
    }
}

/// Default and largest number of `memory_search` results.
const SEARCH_DEFAULT: usize = 10;
const SEARCH_MAX: usize = 50;

/// `memory_search {query, include_history?, limit?}`: hybrid search over remembered facts.
/// Private facts are left out unless the turn's model is local.
pub struct Search {
    memory: Arc<Memory>,
}

impl Search {
    pub fn new(memory: Arc<Memory>) -> Search {
        Search { memory }
    }
}

impl Tool for Search {
    fn name(&self) -> &str {
        "memory_search"
    }

    fn description(&self) -> &str {
        "Search long-term memory about the user (facts, preferences, people, rules). Relevant facts are already listed in the Memory block of the system prompt; use this for an explicit lookup, or with include_history: true for what used to be true (past addresses, old preferences). Returns {facts: [{id, text, kind, current, valid_from, valid_to, source, score}]}, best first."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "query": {"type": "string", "description": "What to look for, in words (any language)."},
                "include_history": {"type": "boolean", "description": "Also return facts that were replaced or forgotten, with their validity periods. Default: false."},
                "limit": {"type": "integer", "minimum": 1, "maximum": SEARCH_MAX, "description": "At most this many facts (default 10)."}
            },
            "required": ["query"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn call<'a>(&'a self, args: Value, ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let query = args["query"].as_str().unwrap_or("").trim().to_string();
            if query.is_empty() {
                return Err("`query` must not be empty".into());
            }
            let limit = args["limit"]
                .as_u64()
                .map_or(SEARCH_DEFAULT, |n| n as usize)
                .clamp(1, SEARCH_MAX);
            let o = SearchOptions {
                limit,
                include_history: args["include_history"].as_bool().unwrap_or(false),
                // Private facts never go to a cloud model (spec: memory-retrieval).
                include_private: ctx.model_local,
            };
            let found = self
                .memory
                .search(&query, o)
                .await
                .map_err(|e| e.to_string())?;
            let facts: Vec<Value> = found
                .into_iter()
                .filter(|h| ctx.model_local || !h.fact.private)
                // only the user scope and this thread's project (spec: project-memory)
                .filter(|h| {
                    let s = ctx.workspace_id.as_deref().map(lh_projects::scope_of);
                    crate::memory::in_scopes(&h.fact, s.as_deref())
                })
                .map(|h| {
                    let current = h.fact.is_current();
                    let score = (h.score * 10_000.0).round() / 10_000.0;
                    let f = crate::memory::wire(h.fact);
                    json!({
                        "id": f.id,
                        "text": f.text,
                        "kind": f.kind,
                        "current": current,
                        "valid_from": f.valid_from,
                        "valid_to": f.valid_to,
                        "source": f.source,
                        "score": score,
                    })
                })
                .collect();
            Ok(json!({ "facts": facts }).to_string())
        })
    }
}
