//! `lh office diff|apply|undo|history` (spec: cli-office; change add-office-edit-xlsx):
//! typed edits of XLSX/DOCX/PPTX files on this machine, without the daemon. Versions are kept
//! under `<data>/office/versions`, shared with the `office_edit` tool.

use std::io::{IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use lh_office::edit::{self, Change, Op, Versions};

use crate::lang::{self, Lang};

#[derive(Subcommand, Debug)]
pub enum OfficeCommand {
    /// Show what operations would change (cell/paragraph: before → after); writes nothing.
    Diff {
        file: PathBuf,
        /// Operations: a JSON file, `-` for stdin, or inline JSON (an array or {"ops": [...]}).
        ops: String,
        #[arg(long)]
        json: bool,
    },
    /// Apply operations after confirmation (`--yes` to skip it); the previous file is kept.
    Apply {
        file: PathBuf,
        /// Operations: a JSON file, `-` for stdin, or inline JSON.
        ops: String,
        #[arg(long, short = 'y')]
        yes: bool,
        #[arg(long)]
        json: bool,
    },
    /// Put back the file as it was before an edit: a version id (prefix) or a file (its newest
    /// edit).
    Undo {
        target: String,
        /// Undo even if the file changed after the edit (the current file is kept).
        #[arg(long)]
        force: bool,
        #[arg(long)]
        json: bool,
    },
    /// Edits kept for undo, newest first.
    History {
        file: Option<PathBuf>,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        #[arg(long)]
        json: bool,
    },
}

fn store() -> Versions {
    Versions::new(edit::versions_dir(&lh_platform::paths::current().data))
}

/// RFC 3339 → local `YYYY-MM-DD HH:MM`.
fn local_time(ts: &str) -> String {
    ts.parse::<jiff::Timestamp>()
        .map(|t| {
            t.to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| ts.to_string())
}

fn fail(m: impl std::fmt::Display) -> ExitCode {
    eprintln!("error: {m}");
    ExitCode::from(1)
}

fn absolute(p: &Path) -> PathBuf {
    let p = if p.is_relative() {
        std::env::current_dir()
            .map(|c| c.join(p))
            .unwrap_or(p.to_path_buf())
    } else {
        p.to_path_buf()
    };
    std::fs::canonicalize(&p).unwrap_or(p)
}

/// Operations from a file, stdin or inline JSON: an array, one object, or `{"ops": [...]}`.
pub fn parse_ops(src: &str) -> Result<Vec<Op>, String> {
    let text = if src == "-" {
        let mut s = String::new();
        std::io::stdin()
            .read_to_string(&mut s)
            .map_err(|e| format!("stdin: {e}"))?;
        s
    } else if src.trim_start().starts_with(['[', '{']) {
        src.to_string()
    } else {
        std::fs::read_to_string(src).map_err(|e| format!("{src}: {e}"))?
    };
    let v: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("operations are not JSON: {e}"))?;
    let list =
        match v {
            serde_json::Value::Array(a) => a,
            serde_json::Value::Object(ref o) if o.contains_key("ops") => o["ops"]
                .as_array()
                .cloned()
                .ok_or("`ops` must be an array")?,
            o @ serde_json::Value::Object(_) => vec![o],
            _ => return Err("operations must be an array of objects".into()),
        };
    list.into_iter()
        .enumerate()
        .map(|(i, o)| serde_json::from_value(o).map_err(|e| format!("operation {}: {e}", i + 1)))
        .collect()
}

/// The diff as an aligned table (values cut to 60 characters).
pub fn table(changes: &[Change], lang: Lang) -> String {
    let cut = |s: &str| {
        let s = s.replace(['\n', '\t'], " ");
        if s.chars().count() > 60 {
            format!("{}…", s.chars().take(60).collect::<String>())
        } else if s.is_empty() {
            "—".into()
        } else {
            s
        }
    };
    let head = match lang {
        Lang::Ru => ["Где", "Было", "Стало"],
        _ => ["Where", "Before", "After"],
    };
    let rows: Vec<[String; 3]> = changes
        .iter()
        .map(|c| [cut(&c.locator), cut(&c.before), cut(&c.after)])
        .collect();
    let w = |i: usize| {
        rows.iter()
            .map(|r| r[i].chars().count())
            .chain([head[i].chars().count()])
            .max()
            .unwrap_or(0)
    };
    let (w0, w1) = (w(0), w(1));
    let pad = |s: &str, n: usize| format!("{s}{}", " ".repeat(n.saturating_sub(s.chars().count())));
    let mut out = format!("{}  {}  {}\n", pad(head[0], w0), pad(head[1], w1), head[2]);
    for r in &rows {
        out.push_str(&format!(
            "{}  {}  {}\n",
            pad(&r[0], w0),
            pad(&r[1], w1),
            r[2]
        ));
    }
    out
}

pub fn run(cmd: OfficeCommand) -> ExitCode {
    let ru = lang::cached() == Lang::Ru;
    let lang = lang::cached();
    match cmd {
        OfficeCommand::Diff { file, ops, json } => {
            let file = absolute(&file);
            let ops = match parse_ops(&ops) {
                Ok(o) => o,
                Err(e) => return fail(e),
            };
            match edit::plan(&file, &ops) {
                Ok(p) if json => {
                    println!(
                        "{}",
                        serde_json::json!({"path": file, "changes": p.changes, "parts": p.parts})
                    );
                    ExitCode::SUCCESS
                }
                Ok(p) => {
                    print!("{}", table(&p.changes, lang));
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        OfficeCommand::Apply {
            file,
            ops,
            yes,
            json,
        } => {
            let file = absolute(&file);
            let ops = match parse_ops(&ops) {
                Ok(o) => o,
                Err(e) => return fail(e),
            };
            let plan = match edit::plan(&file, &ops) {
                Ok(p) => p,
                Err(e) => return fail(e),
            };
            if !yes {
                if json || !std::io::stdin().is_terminal() {
                    return fail(if ru {
                        "нужно подтверждение: добавьте --yes"
                    } else {
                        "confirmation needed: add --yes"
                    });
                }
                print!("{}", table(&plan.changes, lang));
                print!(
                    "{}",
                    if ru {
                        "Применить? [y/N] "
                    } else {
                        "Apply? [y/N] "
                    }
                );
                let _ = std::io::stdout().flush();
                let mut a = String::new();
                let _ = std::io::stdin().read_line(&mut a);
                if !matches!(a.trim().to_lowercase().as_str(), "y" | "yes" | "д" | "да") {
                    println!(
                        "{}",
                        if ru {
                            "Отменено, файл не изменён."
                        } else {
                            "Cancelled; the file is unchanged."
                        }
                    );
                    return ExitCode::from(1);
                }
            }
            match store().apply(&file, &ops) {
                Ok(v) if json => {
                    println!("{}", serde_json::to_string(&v).unwrap_or_default());
                    ExitCode::SUCCESS
                }
                Ok(v) => {
                    if yes {
                        print!("{}", table(&v.changes, lang));
                    }
                    let short = &v.id[..12.min(v.id.len())];
                    println!(
                        "{}",
                        if ru {
                            format!(
                                "Готово: {} изм. Отменить: lh office undo {short}",
                                v.changes.len()
                            )
                        } else {
                            format!(
                                "Done: {} change(s). Undo: lh office undo {short}",
                                v.changes.len()
                            )
                        }
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        OfficeCommand::Undo {
            target,
            force,
            json,
        } => {
            let s = store();
            let id = if Path::new(&target).exists() {
                match s.last_for(&absolute(Path::new(&target))) {
                    Some(v) => v.id,
                    None => {
                        return fail(if ru {
                            format!("нет правок {target}, которые можно отменить")
                        } else {
                            format!("no edit of {target} to undo")
                        });
                    }
                }
            } else {
                target
            };
            match s.undo(&id, force) {
                Ok(v) if json => {
                    println!("{}", serde_json::to_string(&v).unwrap_or_default());
                    ExitCode::SUCCESS
                }
                Ok(v) => {
                    println!(
                        "{}",
                        if ru {
                            format!("Возвращена версия до правки: {}", v.path.display())
                        } else {
                            format!("Restored the version before the edit: {}", v.path.display())
                        }
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        OfficeCommand::History { file, limit, json } => {
            let want = file.map(|f| absolute(&f));
            let list: Vec<_> = store()
                .list()
                .into_iter()
                .filter(|v| want.as_ref().is_none_or(|w| &v.path == w))
                .take(limit)
                .collect();
            if json {
                println!("{}", serde_json::to_string(&list).unwrap_or_default());
                return ExitCode::SUCCESS;
            }
            if list.is_empty() {
                println!(
                    "{}",
                    if ru {
                        "Правок нет."
                    } else {
                        "No edits."
                    }
                );
            }
            for v in list {
                println!(
                    "{}  {}  {}  {}{}",
                    &v.id[..12.min(v.id.len())],
                    local_time(&v.created),
                    v.path.display(),
                    v.changes.len(),
                    match (&v.undone, ru) {
                        (Some(_), true) => " (отменена)",
                        (Some(_), false) => " (undone)",
                        _ => "",
                    }
                );
            }
            ExitCode::SUCCESS
        }
    }
}
