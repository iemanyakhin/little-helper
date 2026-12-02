//! `office_read`, `office_search` (spec: office-read) and `files_search` (spec: file-index):
//! risk `read`, no approval, output untrusted (file contents are data). Like `fs_read` and
//! `shell_read` they keep running without approval after an untrusted result in the turn:
//! only `external` calls ask again then.
//!
//! `office_*` read files inside the allowed roots (`tools.fs.roots`) or files the index
//! covers; Little Helper's own and secret folders are refused by the path policy.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

use futures::future::BoxFuture;
use lh_office::{Limits, Selector};
use lh_proto::Risk;
use serde_json::{Value, json};

use super::Files;
use crate::tools::{Tool, ToolCtx, ToolEnv};

/// Characters of blocks returned by one `office_read` call (the output limit is 32 KiB).
pub const READ_CHARS: usize = 24_000;
/// Matches returned by one `office_search` call.
pub const SEARCH_MATCHES: usize = 30;

/// Rule added to the descriptions: how to cite.
const CITE: &str = "Cite places as «<file>, <locator>», e.g. «Бюджет.xlsx, Лист1!B12», «Отчёт.pdf, стр. 3», «Встреча.pptx, слайд 7».";

fn arg<'a>(args: &'a Value, k: &str) -> &'a str {
    args.get(k).and_then(Value::as_str).unwrap_or("").trim()
}

/// Resolve a path for the office tools: allowed roots first, else an indexed file.
fn resolve(env: Option<&Arc<ToolEnv>>, files: &Files, input: &str) -> Result<PathBuf, String> {
    if input.is_empty() {
        return Err("path is empty".into());
    }
    let policy_err = match env {
        Some(env) => match env.policy().resolve(input) {
            Ok(p) => return Ok(p),
            Err(e) => Some(e),
        },
        None => None,
    };
    let home = lh_platform::paths::home();
    let p = super::expand(input, &home);
    if p.is_absolute() && files.is_indexed(&p) {
        return Ok(p);
    }
    Err(policy_err.unwrap_or_else(|| {
        format!("{input} is neither inside the allowed folders nor an indexed file",)
    }))
}

async fn read_doc(path: PathBuf) -> Result<lh_office::Document, String> {
    tokio::task::spawn_blocking(move || lh_office::read(&path, &Limits::default()))
        .await
        .map_err(|e| format!("office read failed: {e}"))?
        .map_err(|e| e.to_string())
}

fn line_of(b: &lh_office::Block) -> String {
    let text = b.text.replace('\n', "\n    ");
    format!("[{}] {text}", b.locator.key())
}

pub struct OfficeRead {
    pub env: Option<Arc<ToolEnv>>,
    pub files: Arc<Files>,
}

impl Tool for OfficeRead {
    fn name(&self) -> &str {
        "office_read"
    }

    fn description(&self) -> &str {
        "Read an office document or table as blocks with exact locators: XLSX/XLS/ODS (sheet summary, then rows `A12: value | B12: value (=formula)`), DOCX (paragraphs under headings, tables), PPTX (slide shapes, tables, notes), PDF (pages), CSV, Markdown, text. Use `locator` to read part of it: a sheet (`Лист1`), a range (`Лист1!A1:D20`), `slide 3`, `pages 2-4`, `paragraphs 10-20`, `lines 1-50`; use `offset` to continue. Cite places as «<file>, <locator>», e.g. «Бюджет.xlsx, Лист1!B12», «Отчёт.pdf, стр. 3», «Встреча.pptx, слайд 7». No approval needed."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "File path: absolute, ~/..., or relative to the first allowed root."},
                "locator": {"type": "string", "description": "Part to read: `Лист1`, `Лист1!A1:D20`, `slide 3`, `pages 2-4`, `paragraphs 10-20`, `lines 1-50`."},
                "offset": {"type": "integer", "minimum": 0, "description": "Skip this many selected blocks (to continue a cut result)."}
            },
            "required": ["path"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Read
    }

    fn untrusted_output(&self) -> bool {
        true
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let path = resolve(self.env.as_ref(), &self.files, arg(&args, "path"))?;
            let doc = read_doc(path.clone()).await?;
            let sel = match arg(&args, "locator") {
                "" => Selector::default(),
                s => Selector::parse(s),
            };
            let offset = args.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
            let picked: Vec<&lh_office::Block> =
                doc.blocks.iter().filter(|b| sel.matches(b)).collect();
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let mut out = String::new();
            let mut chars = 0usize;
            let mut shown = 0usize;
            let mut last_context: Option<&str> = None;
            for b in picked.iter().skip(offset) {
                let mut piece = String::new();
                if let Some(c) = &b.context
                    && last_context != Some(c.as_str())
                    && shown == 0
                {
                    let _ = writeln!(piece, "(context: {c})");
                }
                last_context = b.context.as_deref();
                let _ = writeln!(piece, "{}", line_of(b));
                if chars + piece.len() > READ_CHARS && shown > 0 {
                    break;
                }
                chars += piece.len();
                out.push_str(&piece);
                shown += 1;
            }
            let total = picked.len();
            let mut head = format!(
                "{name} ({}; {} blocks{}; path {})\n",
                doc.format.as_str(),
                doc.blocks.len(),
                if total != doc.blocks.len() {
                    format!(", {total} selected")
                } else {
                    String::new()
                },
                path.display()
            );
            if total == 0 {
                head.push_str("[no blocks match the locator]\n");
            }
            if offset + shown < total {
                let _ = writeln!(
                    out,
                    "[showing blocks {}–{} of {total}; call again with offset={} for more]",
                    offset + 1,
                    offset + shown,
                    offset + shown
                );
            }
            if let Some(t) = &doc.truncated {
                let _ = writeln!(out, "[{t}]");
            }
            for w in &doc.warnings {
                let _ = writeln!(out, "[warning: {w}]");
            }
            let _ = write!(out, "{CITE}");
            Ok(head + &out)
        })
    }
}

pub struct OfficeSearch {
    pub env: Option<Arc<ToolEnv>>,
    pub files: Arc<Files>,
}

impl Tool for OfficeSearch {
    fn name(&self) -> &str {
        "office_search"
    }

    fn description(&self) -> &str {
        "Find words inside one office document or table (RU/EN word forms match: «бюджета» finds «бюджет»). Returns the best matching places with exact locators (a cell for spreadsheets) and a snippet each; read around a place with office_read. No approval needed."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "File path: absolute, ~/..., or relative to the first allowed root."},
                "query": {"type": "string", "minLength": 1}
            },
            "required": ["path", "query"],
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
            let path = resolve(self.env.as_ref(), &self.files, arg(&args, "path"))?;
            let doc = read_doc(path.clone()).await?;
            let matches = lh_office::search(&doc, arg(&args, "query"), SEARCH_MATCHES);
            let mut out = format!("{} matches in {}\n", matches.len(), path.display());
            for m in &matches {
                let _ = writeln!(
                    out,
                    "- {} [{}]: {}",
                    m.locator.cite(&path, ctx.lang),
                    m.locator.key(),
                    m.snippet
                );
            }
            if matches.is_empty() {
                out.push_str("[nothing found; try other words or office_read]\n");
            }
            let _ = write!(out, "{CITE}");
            Ok(out)
        })
    }
}

pub struct FilesSearch(pub Arc<Files>);

impl Tool for FilesSearch {
    fn name(&self) -> &str {
        "files_search"
    }

    fn description(&self) -> &str {
        "Search the user's indexed documents (project folders and folders chosen in settings: spreadsheets, Word, PowerPoint, PDF, CSV, Markdown, text) by words; RU/EN word forms match. Returns files with the best matching places: citation with locator, path and snippet. Use project=\"current\" for the thread's project. Open a place with office_read. No approval needed."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "query": {"type": "string", "minLength": 1},
                "project": {"type": "string", "description": "Only this project (name or id), or \"current\" for the thread's project."},
                "kind": {"type": "string", "enum": lh_office::KINDS},
                "limit": {"type": "integer", "minimum": 1, "maximum": 50}
            },
            "required": ["query"],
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
            let project = match arg(&args, "project") {
                "" => None,
                "current" => Some(ctx.workspace_id.clone().ok_or(
                    "this thread is not linked to a project; search without project or name one",
                )?),
                key => Some(
                    self.0
                        .project_id(key)
                        .await
                        .ok_or_else(|| format!("project `{key}` not found"))?,
                ),
            };
            let kinds = match arg(&args, "kind") {
                "" => vec![],
                k => vec![k.to_string()],
            };
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(10) as usize;
            let r = self
                .0
                .search(arg(&args, "query"), project, kinds, None, limit)
                .await?;
            let mut out = String::new();
            if r.groups.is_empty() {
                out.push_str("Nothing found in the index.");
                if r.indexing {
                    out.push_str(" The index is still being built; results may be incomplete.");
                }
                return Ok(out);
            }
            for (i, g) in r.groups.iter().enumerate() {
                let _ = writeln!(out, "{}. {} ({}, {})", i + 1, g.name, g.format, g.path);
                for h in &g.hits {
                    let _ = writeln!(out, "   - {} [{}]: {}", h.cite, h.locator, h.snippet);
                }
            }
            if r.indexing {
                out.push_str("[the index is still being built; results may be incomplete]\n");
            }
            let _ = write!(out, "{CITE}");
            Ok(out)
        })
    }
}
