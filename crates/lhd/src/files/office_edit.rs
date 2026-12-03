//! `office_edit` (spec: office-edit, office-preview): typed edits of XLSX/DOCX/PPTX files
//! inside the allowed roots. Risk `write`: before the user is asked, the operations are
//! validated and applied to an in-memory copy; the approval card shows the diff (cell /
//! paragraph, before → after) and, when LibreOffice is installed, before/after previews.
//! After approval the file is edited atomically and the previous version is kept under
//! `<data>/office/versions` (`lh office undo`). If the file changed after the diff was shown,
//! nothing is written.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use lh_office::edit::{self, Op, Versions};
use lh_office::preview::{self, Previewer};
use lh_proto::Risk;
use serde_json::{Value, json};

use crate::tools::{Tool, ToolCtx, ToolEnv};

/// Changes listed in an approval request (the rest are counted).
pub const DIFF_LINES: usize = 60;
/// Characters of one value in the diff.
pub const DIFF_CELL_CHARS: usize = 160;

pub struct OfficeEdit {
    pub env: Option<Arc<ToolEnv>>,
    /// Where versions are kept (`<data>/office/versions`).
    pub versions: PathBuf,
    /// Cache folder for previews and the LibreOffice profile.
    pub cache: PathBuf,
    /// Render previews when LibreOffice is installed.
    pub previews: bool,
    /// BLAKE3 of the file when its diff was shown, by `thread/call`.
    shown: Mutex<HashMap<String, String>>,
}

impl OfficeEdit {
    pub fn new(env: Option<Arc<ToolEnv>>, data: &Path, cache: &Path) -> OfficeEdit {
        OfficeEdit {
            env,
            versions: edit::versions_dir(data),
            cache: cache.to_path_buf(),
            previews: true,
            shown: Mutex::new(HashMap::new()),
        }
    }

    fn resolve(&self, args: &Value) -> Result<PathBuf, String> {
        let env = self
            .env
            .as_ref()
            .ok_or("file editing is not available: no allowed folders are configured")?;
        let input = args
            .get("path")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if input.is_empty() {
            return Err("path is empty".into());
        }
        let p = env.policy().resolve(input)?;
        if !p.is_file() {
            return Err(format!("{} is not a file", p.display()));
        }
        Ok(p)
    }

    fn key(ctx: &ToolCtx) -> String {
        format!("{}/{}", ctx.thread_id, ctx.call_id)
    }
}

fn ops_of(args: &Value) -> Result<Vec<Op>, String> {
    let raw = args.get("ops").cloned().unwrap_or(Value::Null);
    let list = raw.as_array().ok_or("ops must be an array of operations")?;
    list.iter()
        .enumerate()
        .map(|(i, o)| {
            serde_json::from_value::<Op>(o.clone()).map_err(|e| format!("operation {}: {e}", i + 1))
        })
        .collect()
}

fn hash(b: &[u8]) -> String {
    blake3::hash(b).to_hex().to_string()
}

/// Run blocking work from a sync method called on a runtime thread.
fn blocking<T>(f: impl FnOnce() -> T) -> T {
    match tokio::runtime::Handle::try_current() {
        Ok(h) if h.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread => {
            tokio::task::block_in_place(f)
        }
        _ => f(),
    }
}

const OPS_SCHEMA_HELP: &str = "Operations (all positions 1-based, numbered as office_read shows them):\n\
- XLSX: {\"op\":\"set_cell\",\"cell\":\"Лист1!B3\",\"value\":1240000} (value: number, true/false or text; \"\" clears), \
{\"op\":\"set_formula\",\"cell\":\"Лист1!E14\",\"formula\":\"=SUM(E2:E13)\"}, \
{\"op\":\"insert_rows\",\"sheet\":\"Лист1\",\"at\":5,\"count\":2} (empty rows before row 5; formulas, merged cells and conditional formatting shift), \
{\"op\":\"delete_rows\",\"sheet\":\"Лист1\",\"at\":5,\"count\":1}.\n\
- DOCX: {\"op\":\"replace_text\",\"find\":\"ноябрь\",\"replace\":\"декабрь\",\"paragraph\":4} (paragraph optional: whole document), \
{\"op\":\"table_cell\",\"table\":1,\"row\":2,\"col\":3,\"text\":\"5 600 000\"}, \
{\"op\":\"add_paragraph\",\"after\":4,\"text\":\"…\",\"style\":\"Quote\"} (style optional: formatted like paragraph 4).\n\
- PPTX: {\"op\":\"replace_text\",\"find\":\"…\",\"replace\":\"…\",\"slide\":3,\"shape\":\"Заголовок 1\"} (slide/shape optional), \
{\"op\":\"table_cell\",\"slide\":2,\"table\":1,\"row\":2,\"col\":2,\"text\":\"…\"}.\n\
Operations apply in order. Formatting (styles, number formats, runs, merged cells) is kept.";

impl Tool for OfficeEdit {
    fn name(&self) -> &str {
        "office_edit"
    }

    fn description(&self) -> &str {
        "Edit an XLSX, DOCX or PPTX file by typed operations, keeping its formatting. Read the file with office_read first to get exact cells, paragraphs, tables and slides. The user approves a diff (cell/paragraph: before → after) first; the previous version is kept and can be undone (`lh office undo`). Excel recalculates formulas when the file is opened."
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "path": {"type": "string", "description": "File path: absolute, ~/..., or relative to the first allowed root."},
                "ops": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": edit::MAX_OPS,
                    "description": OPS_SCHEMA_HELP,
                    "items": {
                        "type": "object",
                        "properties": {
                            "op": {"type": "string", "enum": ["set_cell", "set_formula", "insert_rows", "delete_rows", "replace_text", "table_cell", "add_paragraph"]},
                            "cell": {"type": "string"},
                            "value": {"type": ["number", "string", "boolean"]},
                            "formula": {"type": "string"},
                            "sheet": {"type": "string"},
                            "at": {"type": "integer", "minimum": 1},
                            "count": {"type": "integer", "minimum": 1},
                            "find": {"type": "string"},
                            "replace": {"type": "string"},
                            "paragraph": {"type": "integer", "minimum": 1},
                            "slide": {"type": "integer", "minimum": 1},
                            "shape": {"type": "string"},
                            "table": {"type": "integer", "minimum": 1},
                            "row": {"type": "integer", "minimum": 1},
                            "col": {"type": "integer", "minimum": 1},
                            "text": {"type": "string"},
                            "after": {"type": "integer", "minimum": 1},
                            "style": {"type": "string"}
                        },
                        "required": ["op"],
                        "additionalProperties": false
                    }
                }
            },
            "required": ["path", "ops"],
            "additionalProperties": false
        })
    }

    fn risk(&self) -> Risk {
        Risk::Write
    }

    fn prepare_in(&self, args: &Value, ctx: &ToolCtx) -> Result<Option<String>, String> {
        let path = self.resolve(args)?;
        let ops = ops_of(args)?;
        let format = lh_office::Format::from_path(&path)
            .ok_or_else(|| format!("{} is not an office document", path.display()))?;
        edit::validate(format, &ops).map_err(|e| e.to_string())?;
        let bytes =
            std::fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let file_hash = hash(&bytes);
        let plan = blocking(|| edit::plan_bytes(format, bytes.clone(), &ops))
            .map_err(|e| e.to_string())?;
        let mut details = edit::describe(&path, &plan.changes, DIFF_LINES, DIFF_CELL_CHARS);
        if self.previews
            && let Some(pv) = Previewer::find(&self.cache)
        {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| format!("file.{}", format.as_str()));
            let page = plan
                .changes
                .first()
                .map(|c| preview::page_of(&c.locator))
                .unwrap_or(1);
            match blocking(|| pv.before_after(&bytes, &plan.bytes, &name, page)) {
                Ok((a, b)) => details.push_str(&format!(
                    "preview before: {}\npreview after: {}\n",
                    a.file.display(),
                    b.file.display()
                )),
                Err(e) => details.push_str(&format!("preview: unavailable ({e})\n")),
            }
        }
        self.shown
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(Self::key(ctx), file_hash);
        Ok(Some(details))
    }

    fn call<'a>(&'a self, args: Value, ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        Box::pin(async move {
            let path = self.resolve(&args)?;
            let ops = ops_of(&args)?;
            let shown = self
                .shown
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&Self::key(ctx));
            let store = Versions::new(self.versions.clone());
            let p = path.clone();
            let v = tokio::task::spawn_blocking(move || -> Result<edit::Version, String> {
                let format = lh_office::Format::from_path(&p)
                    .ok_or_else(|| format!("{} is not an office document", p.display()))?;
                let original = std::fs::read(&p).map_err(|e| format!("cannot read {}: {e}", p.display()))?;
                if let Some(h) = shown
                    && hash(&original) != h
                {
                    return Err(format!(
                        "{} changed after the diff was shown; nothing was written. Read it again and propose the edit again.",
                        p.display()
                    ));
                }
                let plan = edit::plan_bytes(format, original.clone(), &ops).map_err(|e| e.to_string())?;
                store.commit(&p, &ops, &original, plan).map_err(|e| e.to_string())
            })
            .await
            .map_err(|e| format!("office edit failed: {e}"))??;
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            ctx.done.push(
                lh_core::tr!(ctx.lang, "done.office_edit", name = name),
                Some(crate::undo::UndoOp::OfficeUndo {
                    version: v.id.clone(),
                }),
            );
            let short = &v.id[..12.min(v.id.len())];
            let mut out = format!(
                "edited {}: {} change(s): {}.\nThe previous version is kept (version {short}); undo with `lh office undo {short}`.",
                path.display(),
                v.changes.len(),
                v.changes
                    .iter()
                    .take(20)
                    .map(|c| c.locator.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("xlsx") || e.eq_ignore_ascii_case("xlsm"))
            {
                out.push_str(" Formulas are recalculated when the file is opened in Excel; cached values read before that may be stale.");
            }
            Ok(out)
        })
    }
}
