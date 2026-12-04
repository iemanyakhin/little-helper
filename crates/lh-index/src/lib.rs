//! File index (spec: file-index; change add-file-index, concept §5.9.2).
//!
//! Chosen folders ("roots": the `index.roots` setting and every workspace project folder) are
//! walked with the ripgrep `ignore` walker (`.gitignore`, `.ignore`, `.lhignore`, hidden files
//! skipped, size limit), every supported file is read by [`lh_office`] into blocks with
//! locators, blocks are grouped into chunks (never across a sheet, slide, page or section),
//! and chunks go into a tantivy index whose text field uses the memory search's RU/EN stemming
//! tokenizer ([`lh_memory::search::StemTokenizer`]).
//!
//! The index is a rebuildable cache: `<dir>/tantivy` plus a manifest `<dir>/files.db` (path,
//! size, mtime, BLAKE3 hash, projects, status). A sync reads only files whose size or mtime
//! changed *and* whose content hash differs (or whose project set changed); files that vanished
//! or left every root are dropped. The watcher ([`watch`]) feeds changed paths to
//! [`FileIndex::update`] after a debounce. Vector embeddings are out of scope (see design).

pub mod watch;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use lh_core::i18n::Lang;
use lh_memory::search::{StemTokenizer, TOKENIZER};
use lh_office::{Block, BlockKind, Format, Locator};
use serde::{Deserialize, Serialize};
use tantivy::collector::TopDocs;
use tantivy::query::{BooleanQuery, BoostQuery, Occur, Query as TQuery, TermQuery};
use tantivy::schema::{
    Field, IndexRecordOption, STORED, STRING, Schema, TextFieldIndexing, TextOptions, Value,
};
use tantivy::{Index, IndexReader, IndexWriter, ReloadPolicy, TantivyDocument, Term};

/// Bump when the schema or the chunk format changes: the index is then rebuilt.
pub const SCHEMA_VERSION: u32 = 1;
/// Characters per chunk (a chunk never crosses a unit: sheet, slide, page, section).
pub const CHUNK_CHARS: usize = 1500;
/// Indexing memory of the single writer thread.
const WRITER_BYTES: usize = 30_000_000;
/// Files read in parallel and committed together.
const BATCH: usize = 64;
/// Weight of a file-name match relative to a text match.
const NAME_BOOST: f32 = 2.0;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("file index: {0}")]
    Store(String),
}

pub type Result<T> = std::result::Result<T, Error>;

fn err(what: &'static str) -> impl Fn(tantivy::TantivyError) -> Error {
    move |e| Error::Store(format!("{what}: {e}"))
}

fn db_err(e: rusqlite::Error) -> Error {
    Error::Store(format!("manifest: {e}"))
}

/// A folder to index.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Root {
    pub path: PathBuf,
    /// The workspace project this folder is, if any (its id).
    pub project: Option<String>,
}

/// What to index.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub roots: Vec<Root>,
    /// Never indexed, even inside a root (Little Helper's own folders, secret folders).
    pub exclude: Vec<PathBuf>,
    /// Largest file indexed (bytes).
    pub max_file_bytes: u64,
    /// Index hidden files and folders too.
    pub include_hidden: bool,
    /// Per-file read limits.
    pub read: lh_office::Limits,
}

impl Default for Config {
    fn default() -> Config {
        Config {
            roots: vec![],
            exclude: vec![],
            max_file_bytes: 50 * 1024 * 1024,
            include_hidden: false,
            read: lh_office::Limits {
                timeout: Duration::from_secs(20),
                ..Default::default()
            },
        }
    }
}

impl Config {
    /// The roots containing `path`.
    fn roots_of(&self, path: &Path) -> Vec<&Root> {
        self.roots
            .iter()
            .filter(|r| path.starts_with(&r.path))
            .collect()
    }

    /// Whether `path` is under a root, not excluded, not hidden below its root (unless
    /// allowed), a supported format and not an Office lock file. Ignore files are checked by
    /// the walker, not here.
    pub fn wants(&self, path: &Path) -> bool {
        let roots = self.roots_of(path);
        if roots.is_empty() || self.exclude.iter().any(|e| path.starts_with(e)) {
            return false;
        }
        // Pictures are read only on request (OCR is too slow for every photo in a folder).
        if matches!(Format::from_path(path), None | Some(Format::Image)) {
            return false;
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default();
        if name.starts_with("~$") || name.starts_with(".~lock") {
            return false;
        }
        if !self.include_hidden {
            let hidden = roots.iter().all(|r| {
                path.strip_prefix(&r.path)
                    .map(|rel| {
                        rel.components()
                            .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
                    })
                    .unwrap_or(true)
            });
            if hidden {
                return false;
            }
        }
        true
    }

    fn projects_of(&self, path: &Path) -> Vec<String> {
        let set: BTreeSet<String> = self
            .roots_of(path)
            .into_iter()
            .filter_map(|r| r.project.clone())
            .collect();
        set.into_iter().collect()
    }

    fn root_of(&self, path: &Path) -> Option<PathBuf> {
        // the deepest root holding the file
        self.roots_of(path)
            .into_iter()
            .max_by_key(|r| r.path.components().count())
            .map(|r| r.path.clone())
    }
}

/// Progress of a sync, for SSE and the CLI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Progress {
    /// `scan`, `index` or `done`.
    pub phase: String,
    pub done: u64,
    pub total: u64,
    /// The file being read (index phase).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
}

/// What a sync or update did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    /// Files found under the roots.
    pub seen: u64,
    /// Files read and (re)indexed.
    pub indexed: u64,
    /// Files whose size/mtime changed but whose content did not.
    pub unchanged: u64,
    pub removed: u64,
    pub errors: u64,
    pub millis: u64,
    /// The sync was cancelled before the end.
    pub cancelled: bool,
}

/// Counts for one root.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RootCount {
    pub path: PathBuf,
    pub files: u64,
    pub errors: u64,
}

/// What the index holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub files: u64,
    pub chunks: u64,
    pub errors: u64,
    pub roots: Vec<RootCount>,
    /// The last indexed time (Unix seconds).
    pub last_indexed: Option<i64>,
    /// Bytes on disk (index and manifest).
    pub bytes: u64,
}

/// One file with an error, for status views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileError {
    pub path: PathBuf,
    pub error: String,
}

/// A search request.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    pub text: String,
    /// Only files of this workspace project.
    pub project: Option<String>,
    /// Only these kinds ([`lh_office::KINDS`]).
    pub kinds: Vec<String>,
    /// Only files under this folder.
    pub under: Option<PathBuf>,
    pub limit: usize,
    pub lang: Lang,
}

/// One result: a chunk, the line that matched best and its locator.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hit {
    pub path: PathBuf,
    pub name: String,
    pub kind: String,
    pub format: String,
    pub projects: Vec<String>,
    pub locator: Locator,
    /// `Лист1!B12`, `слайд 3 › «Итоги»`.
    pub label: String,
    /// `Бюджет.xlsx, Лист1!B12`.
    pub cite: String,
    pub snippet: String,
    /// UTF-16 offsets `[start, end)` of matched words in `snippet`.
    pub highlights: Vec<[u32; 2]>,
    pub score: f32,
    /// Modification time (Unix seconds).
    pub mtime: i64,
}

#[derive(Clone, Copy)]
struct Fields {
    path: Field,
    name: Field,
    text: Field,
    locs: Field,
    kind: Field,
    format: Field,
    project: Field,
    mtime: Field,
}

fn schema() -> (Schema, Fields) {
    let mut b = Schema::builder();
    let stemmed = TextOptions::default()
        .set_indexing_options(
            TextFieldIndexing::default()
                .set_tokenizer(TOKENIZER)
                .set_index_option(IndexRecordOption::WithFreqs),
        )
        .set_stored();
    let f = Fields {
        path: b.add_text_field("path", STRING | STORED),
        name: b.add_text_field("name", stemmed.clone()),
        text: b.add_text_field("text", stemmed),
        locs: b.add_text_field("locs", STORED),
        kind: b.add_text_field("kind", STRING | STORED),
        format: b.add_text_field("format", STORED),
        project: b.add_text_field("project", STRING | STORED),
        mtime: b.add_i64_field("mtime", STORED),
    };
    (b.build(), f)
}

/// Where a block's lines start inside a chunk.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Loc {
    /// First line (0-based) of the block in the chunk text.
    l: u32,
    k: BlockKind,
    loc: Locator,
}

/// A chunk: text, per-block locators, unit.
#[derive(Debug, Default)]
struct Chunk {
    text: String,
    locs: Vec<Loc>,
    lines: u32,
}

impl Chunk {
    fn push(&mut self, b: &Block, with_context: bool) {
        if with_context && let Some(c) = &b.context {
            self.push_lines(c, b.kind, &b.locator);
        }
        self.push_lines(&b.text, b.kind, &b.locator);
    }

    fn push_lines(&mut self, text: &str, kind: BlockKind, loc: &Locator) {
        self.locs.push(Loc {
            l: self.lines,
            k: kind,
            loc: loc.clone(),
        });
        for line in text.lines() {
            if !self.text.is_empty() {
                self.text.push('\n');
            }
            self.text.push_str(line);
            self.lines += 1;
        }
    }
}

/// Group blocks into chunks of about [`CHUNK_CHARS`], never across units; each chunk starts
/// with the context (header row, slide title, section) of its first block.
fn chunks(blocks: &[Block]) -> Vec<Chunk> {
    let mut out: Vec<Chunk> = Vec::new();
    let mut cur = Chunk::default();
    let mut unit: Option<&str> = None;
    for b in blocks {
        let new_unit = unit != Some(b.unit.as_str());
        if !cur.text.is_empty() && (new_unit || cur.text.len() + b.text.len() > CHUNK_CHARS * 2) {
            out.push(std::mem::take(&mut cur));
        }
        let fresh = cur.text.is_empty();
        cur.push(b, fresh);
        unit = Some(b.unit.as_str());
        if cur.text.chars().count() >= CHUNK_CHARS {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.text.is_empty() {
        out.push(cur);
    }
    out
}

/// A manifest row.
#[derive(Debug, Clone)]
struct FileRow {
    size: u64,
    mtime: i64,
    hash: String,
    projects: String,
}

/// A file found by the walk.
#[derive(Debug, Clone)]
struct Found {
    path: PathBuf,
    size: u64,
    mtime: i64,
}

fn mtime_ns(m: &std::fs::Metadata) -> i64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0)
}

fn now_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut h = blake3::Hasher::new();
    let mut f = std::fs::File::open(path)?;
    std::io::copy(&mut f, &mut h)?;
    Ok(h.finalize().to_hex().to_string())
}

struct Inner {
    writer: IndexWriter,
}

/// The index: tantivy + manifest.
pub struct FileIndex {
    dir: PathBuf,
    index: Index,
    reader: IndexReader,
    fields: Fields,
    inner: Mutex<Inner>,
    db: Mutex<rusqlite::Connection>,
}

const MANIFEST: &str = "
CREATE TABLE IF NOT EXISTS files (
    path TEXT PRIMARY KEY,
    root TEXT NOT NULL,
    size INTEGER NOT NULL,
    mtime INTEGER NOT NULL,
    hash TEXT NOT NULL,
    format TEXT NOT NULL,
    projects TEXT NOT NULL,
    chunks INTEGER NOT NULL,
    status TEXT NOT NULL,
    error TEXT,
    indexed_at INTEGER NOT NULL
);
";

impl FileIndex {
    /// Open (or create) the index in `dir`. An index of another schema version, or one that
    /// cannot be opened, is wiped and starts empty (the next sync fills it).
    pub fn open(dir: &Path) -> Result<FileIndex> {
        let version_file = dir.join("version");
        let ok_version = std::fs::read_to_string(&version_file)
            .ok()
            .and_then(|v| v.trim().parse::<u32>().ok())
            == Some(SCHEMA_VERSION);
        let tdir = dir.join("tantivy");
        let (schema, fields) = schema();
        let existing = if ok_version {
            Index::open_in_dir(&tdir)
                .ok()
                .filter(|i| i.schema() == schema)
        } else {
            None
        };
        let index = match existing {
            Some(i) => i,
            None => {
                if dir.exists() {
                    tracing::info!(dir = %dir.display(), "file index: starting a new index");
                    std::fs::remove_dir_all(dir).map_err(|e| {
                        Error::Store(format!("cannot clear {}: {e}", dir.display()))
                    })?;
                }
                std::fs::create_dir_all(&tdir)
                    .map_err(|e| Error::Store(format!("cannot create {}: {e}", tdir.display())))?;
                std::fs::write(&version_file, SCHEMA_VERSION.to_string())
                    .map_err(|e| Error::Store(format!("cannot write version: {e}")))?;
                Index::create_in_dir(&tdir, schema).map_err(err("create"))?
            }
        };
        index.tokenizers().register(TOKENIZER, StemTokenizer);
        let writer = index
            .writer_with_num_threads(1, WRITER_BYTES)
            .map_err(err("open writer"))?;
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()
            .map_err(err("open reader"))?;
        let db = rusqlite::Connection::open(dir.join("files.db")).map_err(db_err)?;
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;")
            .map_err(db_err)?;
        db.execute_batch(MANIFEST).map_err(db_err)?;
        Ok(FileIndex {
            dir: dir.to_path_buf(),
            index,
            reader,
            fields,
            inner: Mutex::new(Inner { writer }),
            db: Mutex::new(db),
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Remove everything (a rebuild starts with this, then syncs).
    pub fn clear(&self) -> Result<()> {
        let mut i = self.inner.lock().expect("index writer");
        i.writer.delete_all_documents().map_err(err("clear"))?;
        i.writer.commit().map_err(err("commit"))?;
        drop(i);
        self.reader.reload().map_err(err("reload"))?;
        self.db
            .lock()
            .expect("manifest")
            .execute("DELETE FROM files", [])
            .map_err(db_err)?;
        Ok(())
    }

    fn rows(&self) -> Result<HashMap<PathBuf, FileRow>> {
        let db = self.db.lock().expect("manifest");
        let mut st = db
            .prepare("SELECT path, size, mtime, hash, projects FROM files")
            .map_err(db_err)?;
        let rows = st
            .query_map([], |r| {
                Ok((
                    PathBuf::from(r.get::<_, String>(0)?),
                    FileRow {
                        size: r.get::<_, i64>(1)? as u64,
                        mtime: r.get(2)?,
                        hash: r.get(3)?,
                        projects: r.get(4)?,
                    },
                ))
            })
            .map_err(db_err)?;
        rows.collect::<std::result::Result<_, _>>().map_err(db_err)
    }

    /// Walk the roots: supported files that pass the ignore rules.
    fn walk(&self, cfg: &Config, start: &Path, depth: Option<usize>) -> Vec<Found> {
        let mut out = Vec::new();
        let b = walker(cfg, start, depth);
        for e in b.build().flatten() {
            if !e.file_type().is_some_and(|t| t.is_file()) {
                continue;
            }
            let path = e.path();
            if !cfg.wants(path) {
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            out.push(Found {
                path: path.to_path_buf(),
                size: m.len(),
                mtime: mtime_ns(&m),
            });
        }
        out
    }

    /// Bring the index in line with the roots: read new and changed files, drop vanished
    /// ones. `cancel` stops between batches (what is done stays committed).
    pub fn sync(
        &self,
        cfg: &Config,
        progress: &(dyn Fn(Progress) + Sync),
        cancel: &AtomicBool,
    ) -> Result<Report> {
        let start = Instant::now();
        progress(Progress {
            phase: "scan".into(),
            done: 0,
            total: 0,
            current: None,
        });
        let mut found: Vec<Found> = Vec::new();
        let mut seen: HashSet<PathBuf> = HashSet::new();
        for r in &cfg.roots {
            if !r.path.is_dir() {
                continue;
            }
            for f in self.walk(cfg, &r.path, None) {
                if seen.insert(f.path.clone()) {
                    found.push(f);
                }
            }
        }
        let rows = self.rows()?;
        let gone: Vec<PathBuf> = rows
            .keys()
            .filter(|p| !seen.contains(*p))
            .cloned()
            .collect();
        let mut report = self.apply(cfg, found, &rows, gone, progress, cancel)?;
        report.millis = start.elapsed().as_millis() as u64;
        progress(Progress {
            phase: "done".into(),
            done: report.indexed + report.unchanged,
            total: report.indexed + report.unchanged,
            current: None,
        });
        Ok(report)
    }

    /// Re-check these paths (watcher events): changed files are re-read, missing ones (and
    /// everything under a missing folder) dropped, new folders walked.
    pub fn update(&self, cfg: &Config, paths: &[PathBuf]) -> Result<Report> {
        let start = Instant::now();
        let rows = self.rows()?;
        let mut found: Vec<Found> = Vec::new();
        let mut gone: Vec<PathBuf> = Vec::new();
        let mut seen: HashSet<PathBuf> = HashSet::new();
        for p in paths {
            if p.is_dir() {
                if cfg.roots_of(p).is_empty() {
                    continue;
                }
                for f in self.walk(cfg, p, None) {
                    if seen.insert(f.path.clone()) {
                        found.push(f);
                    }
                }
            } else if p.is_file() {
                let listed = if reachable(cfg, p) {
                    p.parent()
                        .map(|parent| self.walk(cfg, parent, Some(1)))
                        .unwrap_or_default()
                        .into_iter()
                        .find(|f| &f.path == p)
                } else {
                    None
                };
                match listed {
                    Some(f) => {
                        if seen.insert(f.path.clone()) {
                            found.push(f);
                        }
                    }
                    // now ignored (or no longer wanted)
                    None if rows.contains_key(p) => gone.push(p.clone()),
                    None => {}
                }
            } else {
                gone.extend(rows.keys().filter(|k| k.starts_with(p)).cloned());
            }
        }
        let never = AtomicBool::new(false);
        let mut report = self.apply(cfg, found, &rows, gone, &|_| {}, &never)?;
        report.millis = start.elapsed().as_millis() as u64;
        Ok(report)
    }

    fn apply(
        &self,
        cfg: &Config,
        found: Vec<Found>,
        rows: &HashMap<PathBuf, FileRow>,
        gone: Vec<PathBuf>,
        progress: &(dyn Fn(Progress) + Sync),
        cancel: &AtomicBool,
    ) -> Result<Report> {
        let mut report = Report {
            seen: found.len() as u64,
            ..Default::default()
        };
        // what needs reading
        let mut todo: Vec<(Found, Option<String>)> = Vec::new();
        let mut touched: Vec<(Found, String)> = Vec::new();
        for f in found {
            let projects = cfg.projects_of(&f.path).join(",");
            match rows.get(&f.path) {
                Some(r) if r.size == f.size && r.mtime == f.mtime && r.projects == projects => {}
                Some(r) if r.projects == projects => {
                    let hash = hash_file(&f.path).ok();
                    if hash.as_deref() == Some(r.hash.as_str()) {
                        touched.push((f, r.hash.clone()));
                    } else {
                        todo.push((f, hash));
                    }
                }
                _ => todo.push((f, None)),
            }
        }
        {
            let db = self.db.lock().expect("manifest");
            for (f, _) in &touched {
                db.execute(
                    "UPDATE files SET size = ?2, mtime = ?3 WHERE path = ?1",
                    rusqlite::params![f.path.to_string_lossy(), f.size as i64, f.mtime],
                )
                .map_err(db_err)?;
            }
        }
        report.unchanged = touched.len() as u64;
        if !gone.is_empty() {
            let mut i = self.inner.lock().expect("index writer");
            for p in &gone {
                i.writer.delete_term(Term::from_field_text(
                    self.fields.path,
                    &p.to_string_lossy(),
                ));
            }
            i.writer.commit().map_err(err("commit"))?;
            drop(i);
            self.reader.reload().map_err(err("reload"))?;
            let db = self.db.lock().expect("manifest");
            for p in &gone {
                db.execute("DELETE FROM files WHERE path = ?1", [p.to_string_lossy()])
                    .map_err(db_err)?;
            }
            report.removed = gone.len() as u64;
        }
        let total = todo.len() as u64;
        let threads = std::thread::available_parallelism()
            .map(|n| (n.get() / 2).clamp(1, 4))
            .unwrap_or(2);
        let mut done = 0u64;
        for batch in todo.chunks(BATCH) {
            if cancel.load(Ordering::Relaxed) {
                report.cancelled = true;
                break;
            }
            progress(Progress {
                phase: "index".into(),
                done,
                total,
                current: batch.first().map(|(f, _)| f.path.display().to_string()),
            });
            let read: Vec<(
                usize,
                std::result::Result<lh_office::Document, String>,
                String,
            )> = std::thread::scope(|s| {
                let per = batch.len().div_ceil(threads);
                let handles: Vec<_> = batch
                    .chunks(per.max(1))
                    .enumerate()
                    .map(|(part, files)| {
                        s.spawn(move || {
                            files
                                .iter()
                                .enumerate()
                                .map(|(i, (f, h))| {
                                    let hash = h
                                        .clone()
                                        .or_else(|| hash_file(&f.path).ok())
                                        .unwrap_or_default();
                                    let doc = lh_office::read(&f.path, &cfg.read)
                                        .map_err(|e| e.to_string());
                                    (part * per + i, doc, hash)
                                })
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                handles
                    .into_iter()
                    .flat_map(|h| h.join().unwrap_or_default())
                    .collect()
            });
            // the manifest rows (what `status` counts) are written only once the batch is
            // committed and the reader sees it: a counted file is a searchable file
            let mut i = self.inner.lock().expect("index writer");
            let mut rows_out = Vec::with_capacity(read.len());
            for (idx, doc, hash) in read {
                let (f, _) = &batch[idx];
                let path_s = f.path.to_string_lossy().into_owned();
                i.writer
                    .delete_term(Term::from_field_text(self.fields.path, &path_s));
                let projects = cfg.projects_of(&f.path);
                let format = Format::from_path(&f.path).expect("walk keeps supported files");
                let root = cfg
                    .root_of(&f.path)
                    .map(|r| r.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let (n_chunks, status, error) = match doc {
                    Ok(doc) => {
                        let cs = chunks(&doc.blocks);
                        for c in &cs {
                            i.writer
                                .add_document(self.doc(&f.path, format, &projects, f.mtime, c))
                                .map_err(err("add"))?;
                        }
                        (cs.len() as i64, "ok", doc.truncated)
                    }
                    Err(e) => {
                        report.errors += 1;
                        tracing::debug!(path = %f.path.display(), "file index: {e}");
                        (0, "error", Some(e))
                    }
                };
                rows_out.push((
                    path_s,
                    root,
                    f.size as i64,
                    f.mtime,
                    hash,
                    format.as_str(),
                    projects.join(","),
                    n_chunks,
                    status,
                    error,
                ));
                report.indexed += 1;
                done += 1;
            }
            i.writer.commit().map_err(err("commit"))?;
            drop(i);
            self.reader.reload().map_err(err("reload"))?;
            let db = self.db.lock().expect("manifest");
            let at = now_s();
            for (path_s, root, size, mtime, hash, format, projects, n_chunks, status, error) in
                rows_out
            {
                db.execute(
                    "INSERT OR REPLACE INTO files (path, root, size, mtime, hash, format, projects, chunks, status, error, indexed_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    rusqlite::params![
                        path_s, root, size, mtime, hash, format, projects, n_chunks, status,
                        error, at
                    ],
                )
                .map_err(db_err)?;
            }
        }
        self.reader.reload().map_err(err("reload"))?;
        Ok(report)
    }

    fn doc(
        &self,
        path: &Path,
        format: Format,
        projects: &[String],
        mtime_ns: i64,
        c: &Chunk,
    ) -> TantivyDocument {
        let f = self.fields;
        let mut d = TantivyDocument::default();
        d.add_text(f.path, path.to_string_lossy());
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        d.add_text(f.name, &name);
        d.add_text(f.text, &c.text);
        d.add_text(
            f.locs,
            serde_json::to_string(&c.locs).expect("locators serialize"),
        );
        d.add_text(f.kind, format.kind());
        d.add_text(f.format, format.as_str());
        for p in projects {
            d.add_text(f.project, p);
        }
        d.add_i64(f.mtime, mtime_ns / 1_000_000_000);
        d
    }

    /// Search chunks: BM25 over RU/EN stems in the text and (boosted) the file name; filters
    /// by project, kind and folder. Each hit names the best-matching line's locator (a
    /// spreadsheet cell when one cell holds the match).
    pub fn search(&self, q: &Query) -> Result<Vec<Hit>> {
        let limit = if q.limit == 0 { 20 } else { q.limit };
        let mut stems: Vec<String> = Vec::new();
        for s in lh_memory::similarity::stems(&q.text) {
            if !stems.contains(&s) {
                stems.push(s);
            }
        }
        if stems.is_empty() {
            return Ok(vec![]);
        }
        let f = self.fields;
        let mut should: Vec<(Occur, Box<dyn TQuery>)> = Vec::new();
        for s in &stems {
            should.push((
                Occur::Should,
                Box::new(TermQuery::new(
                    Term::from_field_text(f.text, s),
                    IndexRecordOption::WithFreqs,
                )),
            ));
            should.push((
                Occur::Should,
                Box::new(BoostQuery::new(
                    Box::new(TermQuery::new(
                        Term::from_field_text(f.name, s),
                        IndexRecordOption::WithFreqs,
                    )),
                    NAME_BOOST,
                )),
            ));
        }
        let mut must: Vec<(Occur, Box<dyn TQuery>)> =
            vec![(Occur::Must, Box::new(BooleanQuery::new(should)))];
        if let Some(p) = &q.project {
            must.push((
                Occur::Must,
                Box::new(TermQuery::new(
                    Term::from_field_text(f.project, p),
                    IndexRecordOption::Basic,
                )),
            ));
        }
        if !q.kinds.is_empty() {
            let kinds: Vec<(Occur, Box<dyn TQuery>)> = q
                .kinds
                .iter()
                .map(|k| {
                    (
                        Occur::Should,
                        Box::new(TermQuery::new(
                            Term::from_field_text(f.kind, k),
                            IndexRecordOption::Basic,
                        )) as Box<dyn TQuery>,
                    )
                })
                .collect();
            must.push((Occur::Must, Box::new(BooleanQuery::new(kinds))));
        }
        let searcher = self.reader.searcher();
        // a folder filter is applied after ranking, so fetch more
        let fetch = if q.under.is_some() { limit * 5 } else { limit };
        let top = searcher
            .search(
                &BooleanQuery::new(must),
                &TopDocs::with_limit(fetch).order_by_score(),
            )
            .map_err(err("search"))?;
        let mut out = Vec::new();
        for (score, addr) in top {
            let d: TantivyDocument = searcher.doc(addr).map_err(err("read"))?;
            let get = |field: Field| {
                d.get_first(field)
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string()
            };
            let path = PathBuf::from(get(f.path));
            if let Some(u) = &q.under
                && !path.starts_with(u)
            {
                continue;
            }
            let text = get(f.text);
            let locs: Vec<Loc> = serde_json::from_str(&get(f.locs)).unwrap_or_default();
            let (locator, snippet) = best_line(&text, &locs, &stems);
            let highlights = utf16_ranges(&snippet, &lh_office::highlights(&snippet, &stems));
            let projects = d
                .get_all(f.project)
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect();
            out.push(Hit {
                name: path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                label: locator.label(q.lang),
                cite: locator.cite(&path, q.lang),
                path,
                kind: get(f.kind),
                format: get(f.format),
                projects,
                locator,
                snippet,
                highlights,
                score,
                mtime: d.get_first(f.mtime).and_then(|v| v.as_i64()).unwrap_or(0),
            });
            if out.len() >= limit {
                break;
            }
        }
        Ok(out)
    }

    /// Counts per root and overall.
    pub fn status(&self) -> Result<Status> {
        let db = self.db.lock().expect("manifest");
        let (files, chunks, errors, last): (i64, i64, i64, Option<i64>) = db
            .query_row(
                "SELECT COUNT(*), COALESCE(SUM(chunks), 0), COALESCE(SUM(status = 'error'), 0), MAX(indexed_at) FROM files",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .map_err(db_err)?;
        let mut st = db
            .prepare("SELECT root, COUNT(*), SUM(status = 'error') FROM files GROUP BY root ORDER BY root")
            .map_err(db_err)?;
        let roots = st
            .query_map([], |r| {
                Ok(RootCount {
                    path: PathBuf::from(r.get::<_, String>(0)?),
                    files: r.get::<_, i64>(1)? as u64,
                    errors: r.get::<_, i64>(2)? as u64,
                })
            })
            .map_err(db_err)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(db_err)?;
        Ok(Status {
            files: files as u64,
            chunks: chunks as u64,
            errors: errors as u64,
            roots,
            last_indexed: last,
            bytes: dir_size(&self.dir),
        })
    }

    /// Files that failed to read (newest first, at most `limit`).
    pub fn errors(&self, limit: usize) -> Result<Vec<FileError>> {
        let db = self.db.lock().expect("manifest");
        let mut st = db
            .prepare("SELECT path, COALESCE(error, '') FROM files WHERE status = 'error' ORDER BY indexed_at DESC LIMIT ?1")
            .map_err(db_err)?;
        st.query_map([limit as i64], |r| {
            Ok(FileError {
                path: PathBuf::from(r.get::<_, String>(0)?),
                error: r.get(1)?,
            })
        })
        .map_err(db_err)?
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(db_err)
    }

    /// Whether `path` is an indexed file (the desktop opens only these).
    pub fn contains(&self, path: &Path) -> bool {
        self.db
            .lock()
            .expect("manifest")
            .query_row(
                "SELECT 1 FROM files WHERE path = ?1",
                [path.to_string_lossy()],
                |_| Ok(()),
            )
            .is_ok()
    }

    /// Number of chunks in the tantivy index.
    pub fn num_chunks(&self) -> u64 {
        self.reader.searcher().num_docs()
    }

    /// The tantivy index (tests).
    pub fn tantivy(&self) -> &Index {
        &self.index
    }
}

fn walker(cfg: &Config, start: &Path, depth: Option<usize>) -> ignore::WalkBuilder {
    let mut b = ignore::WalkBuilder::new(start);
    b.hidden(!cfg.include_hidden)
        .git_ignore(true)
        .git_exclude(true)
        .git_global(false)
        .require_git(false)
        .parents(true)
        .follow_links(false)
        .max_depth(depth)
        .max_filesize(Some(cfg.max_file_bytes))
        .add_custom_ignore_filename(".lhignore");
    let exclude = cfg.exclude.clone();
    b.filter_entry(move |e| !exclude.iter().any(|x| e.path().starts_with(x)));
    b
}

/// Whether the walker would reach `path` from its root: `path` and every folder between it
/// and the root pass the ignore rules (a file inside an ignored folder is ignored even
/// though no rule names the file).
fn reachable(cfg: &Config, path: &Path) -> bool {
    let Some(root) = cfg.root_of(path) else {
        return false;
    };
    let mut cur = path.to_path_buf();
    while cur != root {
        let Some(parent) = cur.parent() else {
            return false;
        };
        let seen = walker(cfg, parent, Some(1))
            .build()
            .flatten()
            .any(|e| e.path() == cur);
        if !seen {
            return false;
        }
        cur = parent.to_path_buf();
    }
    true
}

/// The line of a chunk with the most query stems, its locator (refined to a cell for
/// spreadsheet rows) and a snippet of it.
fn best_line(text: &str, locs: &[Loc], stems: &[String]) -> (Locator, String) {
    let lines: Vec<&str> = text.lines().collect();
    let mut best = (0usize, 0usize);
    for (i, l) in lines.iter().enumerate() {
        let n = lh_office::highlights(l, stems).len();
        if n > best.1 {
            best = (i, n);
        }
    }
    let line = best.0 as u32;
    let entry = locs
        .iter()
        .rev()
        .find(|l| l.l <= line)
        .or_else(|| locs.first());
    let locator = match entry {
        Some(e) => {
            let block = Block {
                locator: e.loc.clone(),
                kind: e.k,
                text: lines.get(best.0).copied().unwrap_or("").to_string(),
                context: None,
                unit: String::new(),
            };
            lh_office::refine(&block, stems)
        }
        None => Locator::Lines { start: 1, end: 1 },
    };
    let l = lines.get(best.0).copied().unwrap_or("").trim();
    let at = lh_office::highlights(l, stems).first().map(|h| h.0);
    (locator, lh_office::cut_around(l, at, 240))
}

/// Byte ranges → UTF-16 ranges (what the desktop's JavaScript indexes).
fn utf16_ranges(s: &str, ranges: &[(usize, usize)]) -> Vec<[u32; 2]> {
    let to16 = |b: usize| s[..b].encode_utf16().count() as u32;
    ranges.iter().map(|(a, b)| [to16(*a), to16(*b)]).collect()
}

fn dir_size(dir: &Path) -> u64 {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            match e.metadata() {
                Ok(m) if m.is_dir() => stack.push(e.path()),
                Ok(m) => total += m.len(),
                Err(_) => {}
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(text: &str, unit: &str, loc: Locator) -> Block {
        Block {
            locator: loc,
            kind: BlockKind::Paragraph,
            text: text.into(),
            context: Some("ctx".into()),
            unit: unit.into(),
        }
    }

    #[test]
    fn chunks_never_cross_units() {
        let bs = vec![
            block(
                "a",
                "slide:1",
                Locator::Slide {
                    slide: 1,
                    shape: None,
                },
            ),
            block(
                "b",
                "slide:1",
                Locator::Slide {
                    slide: 1,
                    shape: None,
                },
            ),
            block(
                "c",
                "slide:2",
                Locator::Slide {
                    slide: 2,
                    shape: None,
                },
            ),
        ];
        let cs = chunks(&bs);
        assert_eq!(cs.len(), 2);
        // context only at the start of a chunk
        assert_eq!(cs[0].text, "ctx\na\nb");
        assert_eq!(cs[1].text, "ctx\nc");
        assert_eq!(cs[1].locs[1].l, 1);
    }

    #[test]
    fn utf16_offsets() {
        let s = "Итог 😀 бюджет";
        let b = s.find("бюджет").unwrap();
        assert_eq!(utf16_ranges(s, &[(b, b + "бюджет".len())]), vec![[8, 14]]);
    }
}
