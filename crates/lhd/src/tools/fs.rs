//! File tools: `fs_list`, `fs_read`, `fs_search` (read) and `fs_write`, `fs_edit` (write)
//! (spec: file-tools; design §1–§4).

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::future::BoxFuture;
use lh_proto::Risk;
use serde_json::{Value, json};

use super::fs_policy::PathPolicy;
use super::{Registry, Tool, ToolCtx, ToolEnv};

/// Lines returned by one `fs_read` call.
pub const MAX_READ_LINES: usize = 2000;
/// Entries returned by one `fs_list` call.
pub const MAX_LIST_ENTRIES: usize = 500;
/// Matches returned by one `fs_search` call.
pub const MAX_MATCHES: usize = 200;
/// Lines of diff (or new-file preview) shown in an approval request.
pub const MAX_DIFF_LINES: usize = 200;
/// Largest file read or edited (bytes).
pub const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
/// Days a previous version is kept under `<cache>/backups`.
pub const BACKUP_DAYS: i64 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    List,
    Read,
    Search,
    Write,
    Edit,
}

/// One of the file tools.
pub struct FsTool {
    env: Arc<ToolEnv>,
    kind: Kind,
}

/// Add the five file tools.
pub fn register(r: Registry, env: &Arc<ToolEnv>) -> Registry {
    [
        Kind::List,
        Kind::Read,
        Kind::Search,
        Kind::Write,
        Kind::Edit,
    ]
    .into_iter()
    .fold(r, |r, kind| {
        r.with(Arc::new(FsTool {
            env: env.clone(),
            kind,
        }))
    })
}

fn arg<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(Value::as_str).unwrap_or("")
}

impl Tool for FsTool {
    fn name(&self) -> &str {
        match self.kind {
            Kind::List => "fs_list",
            Kind::Read => "fs_read",
            Kind::Search => "fs_search",
            Kind::Write => "fs_write",
            Kind::Edit => "fs_edit",
        }
    }

    fn description(&self) -> &str {
        match self.kind {
            Kind::List => {
                "List a folder: kind, size in bytes, modification time and name of each entry (at most 500; .gitignore respected). Paths may be absolute, start with ~, or be relative to the first allowed root folder."
            }
            Kind::Read => {
                "Read a text file with line numbers, at most 2000 lines per call; use start_line/end_line (1-based, inclusive) for more. Binary files are refused."
            }
            Kind::Search => {
                "Search file contents under a folder (or in one file) with a regular expression; .gitignore respected. Returns at most 200 matches as `path:line: text`."
            }
            Kind::Write => {
                "Create or replace a text file with the given content. The user approves a diff first; the previous version is kept for 7 days."
            }
            Kind::Edit => {
                "Replace one exact text fragment in a file. old_text must occur exactly once (include surrounding lines to make it unique). The user approves a diff first; the previous version is kept for 7 days."
            }
        }
    }

    fn parameters(&self) -> Value {
        let path = json!({"type": "string", "description": "File or folder path: absolute, ~/..., or relative to the first allowed root."});
        match self.kind {
            Kind::List => json!({
                "type": "object",
                "properties": {"path": path},
                "additionalProperties": false
            }),
            Kind::Read => json!({
                "type": "object",
                "properties": {
                    "path": path,
                    "start_line": {"type": "integer", "minimum": 1},
                    "end_line": {"type": "integer", "minimum": 1}
                },
                "required": ["path"],
                "additionalProperties": false
            }),
            Kind::Search => json!({
                "type": "object",
                "properties": {
                    "pattern": {"type": "string", "description": "Regular expression (Rust regex syntax)."},
                    "path": path,
                    "case_insensitive": {"type": "boolean"}
                },
                "required": ["pattern"],
                "additionalProperties": false
            }),
            Kind::Write => json!({
                "type": "object",
                "properties": {"path": path, "content": {"type": "string"}},
                "required": ["path", "content"],
                "additionalProperties": false
            }),
            Kind::Edit => json!({
                "type": "object",
                "properties": {
                    "path": path,
                    "old_text": {"type": "string", "minLength": 1},
                    "new_text": {"type": "string"}
                },
                "required": ["path", "old_text", "new_text"],
                "additionalProperties": false
            }),
        }
    }

    fn risk(&self) -> Risk {
        match self.kind {
            Kind::List | Kind::Read | Kind::Search => Risk::Read,
            Kind::Write | Kind::Edit => Risk::Write,
        }
    }

    fn untrusted_output(&self) -> bool {
        matches!(self.kind, Kind::Read | Kind::Search)
    }

    fn prepare(&self, args: &Value) -> Result<Option<String>, String> {
        let policy = self.env.policy();
        match self.kind {
            Kind::Write | Kind::Edit => {
                let plan = plan_change(&policy, self.kind, args)?;
                Ok(Some(plan.describe()))
            }
            _ => Ok(None),
        }
    }

    fn call<'a>(&'a self, args: Value, _ctx: &'a ToolCtx) -> BoxFuture<'a, Result<String, String>> {
        let env = self.env.clone();
        let kind = self.kind;
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                let policy = env.policy();
                match kind {
                    Kind::List => list(&policy, arg(&args, "path")),
                    Kind::Read => read(
                        &policy,
                        arg(&args, "path"),
                        args.get("start_line").and_then(Value::as_u64),
                        args.get("end_line").and_then(Value::as_u64),
                    ),
                    Kind::Search => search(
                        &policy,
                        arg(&args, "pattern"),
                        arg(&args, "path"),
                        args.get("case_insensitive")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                    ),
                    Kind::Write | Kind::Edit => {
                        let plan = plan_change(&policy, kind, &args)?;
                        apply(&plan, &env.paths.cache)
                    }
                }
            })
            .await
            .map_err(|e| format!("file tool failed: {e}"))?
        })
    }
}

fn mtime(m: &std::fs::Metadata) -> String {
    m.modified()
        .ok()
        .and_then(|t| jiff::Timestamp::try_from(t).ok())
        .map(|t| {
            t.to_zoned_datetime(jiff::tz::TimeZone::system())
                .strftime("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| "-".into())
}

fn is_git_dir(e: &ignore::DirEntry) -> bool {
    e.file_name() == ".git"
}

/// `fs_list`.
pub fn list(policy: &PathPolicy, path: &str) -> Result<String, String> {
    let dir = policy.resolve(path)?;
    if !dir.is_dir() {
        return Err(format!(
            "{} is not a folder; use fs_read for files",
            dir.display()
        ));
    }
    let mut entries: Vec<(bool, String, u64, String)> = Vec::new();
    let walk = ignore::WalkBuilder::new(&dir)
        .max_depth(Some(1))
        .hidden(false)
        .require_git(false)
        .filter_entry(|e| !is_git_dir(e))
        .build();
    let mut total = 0usize;
    for e in walk.flatten() {
        if e.depth() == 0 || policy.is_protected(e.path()) {
            continue;
        }
        total += 1;
        if entries.len() >= MAX_LIST_ENTRIES {
            continue;
        }
        let Ok(m) = e.path().metadata().or_else(|_| e.path().symlink_metadata()) else {
            continue;
        };
        let name = e.file_name().to_string_lossy().into_owned();
        entries.push((m.is_dir(), name, m.len(), mtime(&m)));
    }
    entries.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut out = format!("{} ({} entries)\n", dir.display(), total);
    for (is_dir, name, size, time) in &entries {
        if *is_dir {
            let _ = writeln!(out, "dir   {:>10}  {time}  {name}/", "-");
        } else {
            let _ = writeln!(out, "file  {size:>10}  {time}  {name}");
        }
    }
    if total > entries.len() {
        let _ = writeln!(
            out,
            "[{} more entries not shown; list a subfolder or use fs_search]",
            total - entries.len()
        );
    }
    Ok(out)
}

/// Text of a file, or an error for folders, huge and binary files.
fn read_text(p: &Path) -> Result<String, String> {
    let m = std::fs::metadata(p).map_err(|e| format!("cannot read {}: {e}", p.display()))?;
    if m.is_dir() {
        return Err(format!(
            "{} is a folder; use fs_list for folders",
            p.display()
        ));
    }
    if m.len() > MAX_FILE_BYTES {
        return Err(format!(
            "{} is too large ({} bytes, limit {MAX_FILE_BYTES})",
            p.display(),
            m.len()
        ));
    }
    let bytes = std::fs::read(p).map_err(|e| format!("cannot read {}: {e}", p.display()))?;
    let head = &bytes[..bytes.len().min(8192)];
    if head.contains(&0) {
        return Err(format!(
            "{} is a binary file; only text files can be read",
            p.display()
        ));
    }
    String::from_utf8(bytes).map_err(|_| {
        format!(
            "{} is a binary file (not UTF-8 text); only text files can be read",
            p.display()
        )
    })
}

/// `fs_read`.
pub fn read(
    policy: &PathPolicy,
    path: &str,
    start: Option<u64>,
    end: Option<u64>,
) -> Result<String, String> {
    let p = policy.resolve(path)?;
    let text = read_text(&p)?;
    let lines: Vec<&str> = text.lines().collect();
    let n = lines.len();
    let start = start.unwrap_or(1).max(1) as usize;
    let want_end = end.map(|e| e as usize).unwrap_or(n).min(n);
    let end = want_end.min(start.saturating_add(MAX_READ_LINES - 1));
    let mut out = format!("{} ({n} lines)\n", p.display());
    if start > n {
        let _ = writeln!(out, "[start_line {start} is past the end of the file]");
        return Ok(out);
    }
    let width = end.to_string().len();
    for (i, l) in lines[start - 1..end].iter().enumerate() {
        let _ = writeln!(out, "{:>width$}| {l}", start + i);
    }
    if end < want_end {
        let _ = writeln!(
            out,
            "[showing lines {start}-{end} of {n}; call again with start_line={} for more]",
            end + 1
        );
    }
    Ok(out)
}

/// `fs_search`.
pub fn search(
    policy: &PathPolicy,
    pattern: &str,
    path: &str,
    case_insensitive: bool,
) -> Result<String, String> {
    use grep_regex::RegexMatcherBuilder;
    use grep_searcher::sinks::UTF8;
    use grep_searcher::{BinaryDetection, SearcherBuilder};

    let base = policy.resolve(path)?;
    let matcher = RegexMatcherBuilder::new()
        .case_insensitive(case_insensitive)
        .build(pattern)
        .map_err(|e| format!("invalid regular expression: {e}"))?;
    let mut searcher = SearcherBuilder::new()
        .binary_detection(BinaryDetection::quit(0))
        .line_number(true)
        .build();
    let walk = ignore::WalkBuilder::new(&base)
        .hidden(false)
        .require_git(false)
        .filter_entry(|e| !is_git_dir(e))
        .build();
    let mut hits: Vec<String> = Vec::new();
    let mut more = false;
    'files: for e in walk.flatten() {
        if !e.file_type().is_some_and(|t| t.is_file()) || policy.is_protected(e.path()) {
            continue;
        }
        let path = e.path().to_path_buf();
        let mut full = false;
        let _ = searcher.search_path(
            &matcher,
            &path,
            UTF8(|lnum, line| {
                if hits.len() >= MAX_MATCHES {
                    full = true;
                    return Ok(false);
                }
                let mut text = line.trim_end().to_string();
                if text.len() > 300 {
                    let mut cut = 300;
                    while !text.is_char_boundary(cut) {
                        cut -= 1;
                    }
                    text.truncate(cut);
                    text.push('…');
                }
                hits.push(format!("{}:{lnum}: {text}", path.display()));
                Ok(true)
            }),
        );
        if full {
            more = true;
            break 'files;
        }
    }
    let mut out = format!(
        "{} matches for /{pattern}/ under {}\n",
        hits.len(),
        base.display()
    );
    for h in &hits {
        out.push_str(h);
        out.push('\n');
    }
    if more {
        let _ = writeln!(
            out,
            "[stopped at {MAX_MATCHES} matches; narrow the path or the pattern]"
        );
    }
    Ok(out)
}

/// A checked write: target, old content (if any) and new content.
#[derive(Debug)]
pub struct Plan {
    pub path: PathBuf,
    pub old: Option<String>,
    pub new: String,
}

impl Plan {
    /// Unified diff (3 lines of context) or, for a new file, a preview; at most
    /// [`MAX_DIFF_LINES`] lines.
    pub fn describe(&self) -> String {
        let p = self.path.display().to_string();
        let body = match &self.old {
            Some(old) => similar::TextDiff::from_lines(old.as_str(), self.new.as_str())
                .unified_diff()
                .context_radius(3)
                .header(&p, &p)
                .to_string(),
            None => {
                let mut s = format!("new file {p} ({} bytes)\n", self.new.len());
                for l in self.new.lines() {
                    let _ = writeln!(s, "+{l}");
                }
                s
            }
        };
        let lines: Vec<&str> = body.lines().collect();
        if lines.len() <= MAX_DIFF_LINES {
            return body;
        }
        let mut s = lines[..MAX_DIFF_LINES].join("\n");
        let _ = write!(
            s,
            "\n[diff truncated: {} more lines]\n",
            lines.len() - MAX_DIFF_LINES
        );
        s
    }
}

/// Check a `fs_write`/`fs_edit` call and compute the new content.
fn plan_change(policy: &PathPolicy, kind: Kind, args: &Value) -> Result<Plan, String> {
    let path = policy.resolve(arg(args, "path"))?;
    let old = if path.exists() {
        Some(read_text(&path)?)
    } else {
        None
    };
    let new = match kind {
        Kind::Write => arg(args, "content").to_string(),
        Kind::Edit => {
            let Some(old) = &old else {
                return Err(format!(
                    "{} does not exist; use fs_write to create it",
                    path.display()
                ));
            };
            let from = arg(args, "old_text");
            match old.matches(from).count() {
                0 => {
                    return Err(format!(
                        "old_text was not found in {}; read the file and copy the fragment exactly",
                        path.display()
                    ));
                }
                1 => old.replacen(from, arg(args, "new_text"), 1),
                n => {
                    return Err(format!(
                        "old_text occurs {n} times in {}; give a longer fragment that occurs exactly once (include surrounding lines)",
                        path.display()
                    ));
                }
            }
        }
        _ => unreachable!("not a write tool"),
    };
    Ok(Plan { path, old, new })
}

/// Write `plan` atomically, keeping the previous version under `<cache>/backups`.
fn apply(plan: &Plan, cache: &Path) -> Result<String, String> {
    let backup = match plan.old {
        Some(_) => Some(backup(&plan.path, cache)?),
        None => None,
    };
    if let Some(parent) = plan.path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    write_atomic(&plan.path, plan.new.as_bytes())
        .map_err(|e| format!("cannot write {}: {e}", plan.path.display()))?;
    Ok(match backup {
        Some(b) => format!(
            "replaced {} ({} bytes); previous version kept for {BACKUP_DAYS} days at {}",
            plan.path.display(),
            plan.new.len(),
            b.display()
        ),
        None => format!("created {} ({} bytes)", plan.path.display(), plan.new.len()),
    })
}

/// Copy `path` to `<cache>/backups/<yyyy-mm-dd>/<uuid>-<filename>`.
fn backup(path: &Path, cache: &Path) -> Result<PathBuf, String> {
    let day = jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .date()
        .to_string();
    let dir = cache.join("backups").join(day);
    std::fs::create_dir_all(&dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let dest = dir.join(format!("{}-{name}", uuid::Uuid::now_v7()));
    std::fs::copy(path, &dest).map_err(|e| {
        format!(
            "cannot keep the previous version in {}: {e}",
            dest.display()
        )
    })?;
    Ok(dest)
}

/// Temp file in the same folder, then rename; the old file's permissions are kept.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.lh-tmp-{}", uuid::Uuid::now_v7()));
    let res = (|| {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        if let Ok(m) = std::fs::metadata(path) {
            std::fs::set_permissions(&tmp, m.permissions())?;
        }
        std::fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// Delete backup folders older than [`BACKUP_DAYS`] days (run at daemon start). Returns how
/// many folders were removed.
pub fn cleanup_backups(cache: &Path, today: jiff::civil::Date) -> usize {
    let Ok(rd) = std::fs::read_dir(cache.join("backups")) else {
        return 0;
    };
    let mut n = 0;
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(day) = name.parse::<jiff::civil::Date>() else {
            continue;
        };
        let age = i64::from((today - day).get_days());
        if age > BACKUP_DAYS && std::fs::remove_dir_all(e.path()).is_ok() {
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fx {
        _t: tempfile::TempDir,
        root: PathBuf,
        cache: PathBuf,
        policy: PathPolicy,
    }

    fn fx() -> Fx {
        let t = tempfile::tempdir().unwrap();
        let home = std::fs::canonicalize(t.path()).unwrap();
        let root = home.join("Projects");
        std::fs::create_dir_all(&root).unwrap();
        let policy = PathPolicy::new(&home, vec![root.clone()], vec![]);
        Fx {
            _t: t,
            cache: home.join("cache"),
            root,
            policy,
        }
    }

    #[test]
    fn binary_file() {
        let f = fx();
        let png = [
            0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d,
        ];
        std::fs::write(f.root.join("pic.png"), png).unwrap();
        let e = read(&f.policy, "pic.png", None, None).unwrap_err();
        assert!(e.contains("binary"), "{e}");
    }

    #[test]
    fn relative_path() {
        let f = fx();
        std::fs::write(f.root.join("a.txt"), "one\ntwo\n").unwrap();
        let out = read(&f.policy, "a.txt", None, None).unwrap();
        assert!(
            out.starts_with(&format!("{} (2 lines)", f.root.join("a.txt").display())),
            "states the absolute path: {out}"
        );
        assert!(out.contains("1| one\n2| two"), "{out}");
    }

    #[test]
    fn read_range_and_line_limit() {
        let f = fx();
        let text: String = (1..=2500).map(|i| format!("l{i}\n")).collect();
        std::fs::write(f.root.join("big.txt"), text).unwrap();
        let out = read(&f.policy, "big.txt", None, None).unwrap();
        assert!(out.contains("2000| l2000"), "tail");
        assert!(!out.contains("l2001"));
        assert!(
            out.contains("start_line=2001"),
            "{}",
            &out[out.len() - 200..]
        );
        let out = read(&f.policy, "big.txt", Some(10), Some(12)).unwrap();
        assert!(out.contains("10| l10\n11| l11\n12| l12\n"), "{out}");
        assert!(!out.contains("l13"));
    }

    #[test]
    fn search() {
        let f = fx();
        std::fs::create_dir_all(f.root.join("src")).unwrap();
        std::fs::write(f.root.join("a.md"), "intro\nTODO: write docs\n").unwrap();
        std::fs::write(f.root.join("src/main.rs"), "fn main() {}\n// TODO fix\n").unwrap();
        std::fs::write(f.root.join("clean.txt"), "nothing here\n").unwrap();
        std::fs::write(f.root.join(".gitignore"), "ignored.txt\n").unwrap();
        std::fs::write(f.root.join("ignored.txt"), "TODO hidden\n").unwrap();
        std::fs::write(f.root.join(".env"), "TODO=secret\n").unwrap();
        let out = super::search(&f.policy, "TODO", "", false).unwrap();
        let a = format!("{}:2: TODO: write docs", f.root.join("a.md").display());
        let b = format!("{}:2: // TODO fix", f.root.join("src/main.rs").display());
        assert!(out.contains(&a), "{out}");
        assert!(out.contains(&b), "{out}");
        assert!(out.starts_with("2 matches"), "{out}");
        assert!(!out.contains("ignored.txt"), ".gitignore respected: {out}");
        assert!(!out.contains(".env"), "protected skipped: {out}");
    }

    #[test]
    fn list_respects_gitignore() {
        let f = fx();
        std::fs::create_dir_all(f.root.join("sub")).unwrap();
        std::fs::write(f.root.join("a.txt"), "hello").unwrap();
        std::fs::write(f.root.join(".gitignore"), "target/\n").unwrap();
        std::fs::create_dir_all(f.root.join("target")).unwrap();
        let out = list(&f.policy, "").unwrap();
        assert!(out.contains("dir"), "{out}");
        assert!(out.contains("sub/"), "{out}");
        assert!(out.contains("    5  "), "size: {out}");
        assert!(out.contains("a.txt"), "{out}");
        assert!(!out.contains("target"), "{out}");
    }

    fn edit_args(path: &str, from: &str, to: &str) -> Value {
        json!({"path": path, "old_text": from, "new_text": to})
    }

    #[test]
    fn ambiguous_edit() {
        let f = fx();
        let p = f.root.join("x.txt");
        std::fs::write(&p, "foo\nbar\nfoo\n").unwrap();
        let e = plan_change(&f.policy, Kind::Edit, &edit_args("x.txt", "foo", "baz")).unwrap_err();
        assert!(e.contains("occurs 2 times"), "{e}");
        assert!(e.contains("longer fragment"), "{e}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "foo\nbar\nfoo\n");
        let e = plan_change(&f.policy, Kind::Edit, &edit_args("x.txt", "nope", "x")).unwrap_err();
        assert!(e.contains("not found"), "{e}");
    }

    #[test]
    fn edit_diff_and_apply() {
        let f = fx();
        let p = f.root.join("x.txt");
        std::fs::write(&p, "a\nb\nc\n").unwrap();
        let plan = plan_change(&f.policy, Kind::Edit, &edit_args("x.txt", "b\n", "B\n")).unwrap();
        let d = plan.describe();
        assert!(d.contains("-b\n+B\n"), "{d}");
        assert!(d.contains("@@"), "{d}");
        apply(&plan, &f.cache).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "a\nB\nc\n");
    }

    #[test]
    fn previous_version_kept() {
        let f = fx();
        let p = f.root.join("notes.md");
        std::fs::write(&p, "old content\n").unwrap();
        let plan = plan_change(
            &f.policy,
            Kind::Write,
            &json!({"path": "notes.md", "content": "new content\n"}),
        )
        .unwrap();
        let out = apply(&plan, &f.cache).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "new content\n");
        let backup = out.rsplit(" at ").next().unwrap().trim();
        assert!(
            backup.starts_with(f.cache.join("backups").to_str().unwrap()),
            "{out}"
        );
        assert!(backup.ends_with("-notes.md"), "{out}");
        assert_eq!(std::fs::read_to_string(backup).unwrap(), "old content\n");
    }

    #[test]
    fn new_file_preview_and_create() {
        let f = fx();
        let plan = plan_change(
            &f.policy,
            Kind::Write,
            &json!({"path": "new/dir/todo.md", "content": "- one\n- two\n"}),
        )
        .unwrap();
        let d = plan.describe();
        assert!(d.starts_with("new file "), "{d}");
        assert!(d.contains("+- one\n+- two"), "{d}");
        let out = apply(&plan, &f.cache).unwrap();
        assert!(out.starts_with("created "), "{out}");
        assert!(f.root.join("new/dir/todo.md").is_file());
    }

    #[test]
    fn diff_is_limited() {
        let plan = Plan {
            path: "/x".into(),
            old: None,
            new: "l\n".repeat(500),
        };
        let d = plan.describe();
        assert!(
            d.lines().count() <= MAX_DIFF_LINES + 1,
            "{}",
            d.lines().count()
        );
        assert!(d.contains("more lines"), "truncated note");
    }

    #[test]
    fn old_backups_are_cleaned() {
        let f = fx();
        for d in ["2026-11-20", "2026-11-28", "2026-12-01", "not-a-date"] {
            std::fs::create_dir_all(f.cache.join("backups").join(d)).unwrap();
        }
        let today: jiff::civil::Date = "2026-12-01".parse().unwrap();
        assert_eq!(cleanup_backups(&f.cache, today), 1);
        assert!(!f.cache.join("backups/2026-11-20").exists());
        assert!(f.cache.join("backups/2026-11-28").exists());
        assert!(f.cache.join("backups/not-a-date").exists());
    }
}
