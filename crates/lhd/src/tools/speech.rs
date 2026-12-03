//! `speak` (read): read text aloud on this computer (change add-tts). Runs only when the user's
//! latest message asks to hear something («прочитай вслух», «озвучь», "read it aloud"), so the
//! agent never starts talking on its own.

use std::sync::Arc;

use futures::future::BoxFuture;
use lh_proto::Risk;
use lh_proto::speech::SpeakRequest;
use serde_json::{Value, json};

use super::{Tool, ToolCtx};
use crate::speech::{Speaker, asked_to_speak};

pub struct Speak(pub Arc<Speaker>);

/// The answer when the user did not ask to hear anything.
pub const NOT_ASKED: &str = "speak runs only when the user explicitly asks to hear text (\"прочитай вслух\", \"озвучь\", \"read it aloud\"); answer in text instead";

impl Tool for Speak {
    fn name(&self) -> &str {
        "speak"
    }

    fn description(&self) -> &str {
        "Read text aloud on the user's computer with a local system voice. Call it only when the user explicitly asks to hear something: «прочитай вслух», «озвучь», \"read it aloud\". Pass the exact text to read in `text` (for «прочитай вслух свой ответ» pass that answer). Code blocks, tables and links are skipped. Returns at once while the reading continues; a new user message stops it."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "text": {"type": "string", "description": "Text to read aloud (Markdown allowed)."}
            },
            "required": ["text"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn call<'a>(&'a self, args: Value, ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            if !asked_to_speak(&ctx.user_text) {
                return Err(NOT_ASKED.into());
            }
            let text = args["text"].as_str().unwrap_or("").to_string();
            let st = self
                .0
                .speak(SpeakRequest {
                    text,
                    source: Some(format!("tool:{}", ctx.call_id)),
                    ..SpeakRequest::default()
                })
                .await
                .map_err(|e| e.to_string())?;
            Ok(format!(
                "Reading aloud now: {} paragraph(s). It stops by itself, with the stop button, or when the user sends a new message. Do not repeat the text in your answer; a short confirmation is enough.",
                st.paragraphs
            ))
        })
    }
}
