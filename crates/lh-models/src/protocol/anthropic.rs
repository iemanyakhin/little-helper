//! Anthropic Messages API (`POST {base}/v1/messages`, `stream: true`).
//!
//! Structured output: the schema becomes a single forced tool [`EMIT_RESULT_TOOL`]; its arguments
//! are re-emitted as the answer text and the stop reason becomes `end_turn`.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::{
    EMIT_RESULT_TOOL, HttpRequest, Protocol, StreamParser, classify_code, common_headers,
    error_fields, join, merge_extra, parse_args, stream_ended_early,
};
use crate::config::{ProtocolKind, ProviderConfig};
use crate::sse::SseEvent;
use crate::{
    ChatRequest, Event, ModelError, Part, Role, Secret, StopReason, ToolCall, ToolChoice, Usage,
};

/// API version header value.
pub const VERSION: &str = "2023-06-01";

/// `max_tokens` is required by this protocol; used when the request does not set it.
pub const DEFAULT_MAX_TOKENS: u32 = 4096;

pub struct Messages;

fn block(p: &Part) -> Value {
    match p {
        Part::Text(t) => json!({"type": "text", "text": t}),
        Part::ToolCall(c) => {
            json!({"type": "tool_use", "id": c.id, "name": c.name, "input": c.args})
        }
        Part::ToolResult {
            call_id,
            content,
            is_error,
        } => {
            let mut b = json!({"type": "tool_result", "tool_use_id": call_id, "content": content});
            if *is_error {
                b["is_error"] = json!(true);
            }
            b
        }
    }
}

/// Messages with tool results sent as `user` turns; consecutive same-role turns merged
/// (the API requires alternating roles).
fn messages(req: &ChatRequest) -> Vec<Value> {
    let mut out: Vec<(String, Vec<Value>)> = Vec::new();
    for m in &req.messages {
        let role = match m.role {
            Role::Assistant => "assistant",
            Role::User | Role::Tool => "user",
        };
        let blocks: Vec<Value> = m.parts.iter().map(block).collect();
        match out.last_mut() {
            Some((r, b)) if r == role => b.extend(blocks),
            _ => out.push((role.to_string(), blocks)),
        }
    }
    out.into_iter()
        .map(|(role, content)| json!({"role": role, "content": content}))
        .collect()
}

impl Protocol for Messages {
    fn kind(&self) -> ProtocolKind {
        ProtocolKind::AnthropicMessages
    }

    fn build(&self, req: &ChatRequest, model: &str, cfg: &ProviderConfig) -> HttpRequest {
        let mut body = json!({
            "model": model,
            "max_tokens": req.max_tokens.unwrap_or(DEFAULT_MAX_TOKENS),
            "stream": true,
            "messages": messages(req),
        });
        let b = body.as_object_mut().expect("object");
        if let Some(s) = &req.system {
            b.insert("system".into(), json!(s));
        }
        if let Some(t) = req.temperature {
            b.insert("temperature".into(), json!(t));
        }
        if let Some(t) = req.top_p {
            b.insert("top_p".into(), json!(t));
        }
        if !req.stop.is_empty() {
            b.insert("stop_sequences".into(), json!(req.stop));
        }
        if let Some(schema) = &req.response_schema {
            b.insert(
                "tools".into(),
                json!([{
                    "name": EMIT_RESULT_TOOL,
                    "description": "Return the final answer as arguments of this tool.",
                    "input_schema": schema,
                }]),
            );
            b.insert(
                "tool_choice".into(),
                json!({"type": "tool", "name": EMIT_RESULT_TOOL}),
            );
        } else {
            if !req.tools.is_empty() {
                let tools: Vec<Value> = req
                    .tools
                    .iter()
                    .map(|t| {
                        json!({"name": t.name, "description": t.description, "input_schema": t.parameters})
                    })
                    .collect();
                b.insert("tools".into(), json!(tools));
            }
            if let Some(c) = &req.tool_choice {
                let v = match c {
                    ToolChoice::Auto => json!({"type": "auto"}),
                    ToolChoice::None => json!({"type": "none"}),
                    ToolChoice::Required => json!({"type": "any"}),
                    ToolChoice::Tool(name) => json!({"type": "tool", "name": name}),
                };
                b.insert("tool_choice".into(), v);
            }
        }
        // `req.reasoning` is ignored: this adapter never enables extended thinking, which is off
        // by default on this protocol.
        merge_extra(&mut body, &req.extra);
        let mut headers = common_headers(cfg);
        headers.push(("anthropic-version".into(), VERSION.into()));
        HttpRequest {
            url: join(&cfg.base_url, "/v1/messages"),
            headers,
            body,
        }
    }

    fn auth(&self, key: &Secret) -> (&'static str, String) {
        ("x-api-key", key.expose().to_string())
    }

    fn models_url(&self, cfg: &ProviderConfig) -> String {
        join(&cfg.base_url, "/v1/models")
    }

    fn parser(&self, req: &ChatRequest) -> Box<dyn StreamParser> {
        Box::new(Parser {
            structured: req.response_schema.is_some(),
            ..Parser::default()
        })
    }
}

#[derive(Default)]
struct Parser {
    structured: bool,
    /// Tool-use blocks in progress by content index: (id, name, partial JSON).
    tools: BTreeMap<u64, (String, String, String)>,
    usage: Usage,
    saw_usage: bool,
    stop: Option<StopReason>,
    done: bool,
}

impl StreamParser for Parser {
    fn event(&mut self, ev: &SseEvent) -> Vec<Event> {
        if self.done {
            return vec![];
        }
        let Ok(v) = serde_json::from_str::<Value>(&ev.data) else {
            return vec![];
        };
        let ty = v.get("type").and_then(Value::as_str).unwrap_or(&ev.event);
        let idx = v.get("index").and_then(Value::as_u64).unwrap_or(0);
        let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        match ty {
            "message_start" => {
                let u = &v["message"]["usage"];
                if let Some(n) = u.get("input_tokens").and_then(Value::as_u64) {
                    self.usage.input_tokens = Some(n);
                    self.saw_usage = true;
                }
                vec![]
            }
            "content_block_start" => {
                let b = &v["content_block"];
                match b["type"].as_str() {
                    Some("tool_use") => {
                        self.tools
                            .insert(idx, (s(b, "id"), s(b, "name"), String::new()));
                        vec![]
                    }
                    Some("text") => {
                        let t = s(b, "text");
                        if t.is_empty() {
                            vec![]
                        } else {
                            vec![Event::TextDelta(t)]
                        }
                    }
                    _ => vec![],
                }
            }
            "content_block_delta" => {
                let d = &v["delta"];
                match d["type"].as_str() {
                    Some("text_delta") => {
                        let t = s(d, "text");
                        if t.is_empty() {
                            vec![]
                        } else {
                            vec![Event::TextDelta(t)]
                        }
                    }
                    Some("input_json_delta") => {
                        if let Some(t) = self.tools.get_mut(&idx) {
                            t.2.push_str(&s(d, "partial_json"));
                        }
                        vec![]
                    }
                    _ => vec![],
                }
            }
            "content_block_stop" => {
                let Some((id, name, raw)) = self.tools.remove(&idx) else {
                    return vec![];
                };
                match parse_args(&name, &raw) {
                    Ok(args) if self.structured && name == EMIT_RESULT_TOOL => {
                        vec![Event::TextDelta(args.to_string())]
                    }
                    Ok(args) => vec![Event::ToolCall(ToolCall { id, name, args })],
                    Err(e) => {
                        self.done = true;
                        vec![Event::Error(e)]
                    }
                }
            }
            "message_delta" => {
                if let Some(n) = v["usage"].get("output_tokens").and_then(Value::as_u64) {
                    self.usage.output_tokens = Some(n);
                    self.saw_usage = true;
                }
                if let Some(r) = v["delta"]["stop_reason"].as_str() {
                    self.stop = Some(match r {
                        "end_turn" | "stop_sequence" => StopReason::EndTurn,
                        "tool_use" if self.structured => StopReason::EndTurn,
                        "tool_use" => StopReason::ToolUse,
                        "max_tokens" => StopReason::MaxTokens,
                        _ => StopReason::Other,
                    });
                }
                vec![]
            }
            "message_stop" => {
                self.done = true;
                let mut out = Vec::new();
                if self.saw_usage {
                    out.push(Event::Usage(self.usage));
                }
                out.push(Event::Done(self.stop.unwrap_or(StopReason::Other)));
                out
            }
            "error" => {
                self.done = true;
                let (code, message) = error_fields(&v);
                vec![Event::Error(ModelError::new(
                    classify_code(&code, &message),
                    format!("{code}: {message}"),
                ))]
            }
            _ => vec![],
        }
    }

    fn end(&mut self) -> Vec<Event> {
        if self.done {
            vec![]
        } else {
            self.done = true;
            vec![stream_ended_early()]
        }
    }
}
