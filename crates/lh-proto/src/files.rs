//! File index and search wire types (specs: file-index, desktop-search; changes
//! add-file-index, add-search-ui).
//!
//! - `GET /v1/index` → [`IndexStatus`]
//! - `POST /v1/index/roots` / `DELETE /v1/index/roots` with [`IndexRootRequest`] → [`IndexStatus`]
//! - `POST /v1/index/rebuild` → [`IndexStatus`] (202: the rebuild runs in the background)
//! - `GET /v1/index/file?path=` → [`IndexedFile`] (404 when the file is not indexed)
//! - `GET /v1/index/events` → SSE [`INDEX_EVENT`] with [`IndexEvent`]
//! - `GET /v1/search?q=&project=&kind=&path=&limit=` → [`SearchResponse`]

use serde::{Deserialize, Serialize};

/// SSE event name of [`IndexEvent`].
pub const INDEX_EVENT: &str = "index";

/// A folder the index covers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexRoot {
    pub path: String,
    /// `settings` (the `index.roots` setting) or `project` (a workspace project folder).
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_name: Option<String>,
    /// The folder exists.
    pub exists: bool,
    pub files: u64,
    pub errors: u64,
}

/// Progress of the running sync.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexProgress {
    /// `scan`, `index` or `done`.
    pub phase: String,
    pub done: u64,
    pub total: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<String>,
}

/// What the last sync did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexReport {
    pub seen: u64,
    pub indexed: u64,
    pub unchanged: u64,
    pub removed: u64,
    pub errors: u64,
    pub millis: u64,
    pub cancelled: bool,
    /// When it finished (RFC 3339).
    pub finished_at: String,
}

/// A file that could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexError {
    pub path: String,
    pub error: String,
}

/// `GET /v1/index`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexStatus {
    /// `index.enabled`.
    pub enabled: bool,
    /// `idle`, `indexing`, `off` (disabled) or `error` (the index cannot be opened).
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<IndexProgress>,
    pub files: u64,
    pub chunks: u64,
    pub errors: u64,
    /// Index size on disk (bytes).
    pub bytes: u64,
    /// The watcher is running.
    pub watching: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last: Option<IndexReport>,
    pub roots: Vec<IndexRoot>,
    /// Up to 20 files that failed to read, newest first.
    pub recent_errors: Vec<IndexError>,
    /// Why the index is unusable (`state: error`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// `POST|DELETE /v1/index/roots` body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexRootRequest {
    /// A folder (`~` is the home folder).
    pub path: String,
}

/// `GET /v1/index/file?path=`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexedFile {
    pub path: String,
}

/// SSE `index`: progress while a sync runs, `status` after changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexEvent {
    /// `progress`, `done` or `updated` (the watcher re-indexed files).
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<IndexProgress>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<IndexReport>,
}

/// One match inside a file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    /// Machine locator: `Лист1!B12`, `slide 3`, `page 2`, `paragraph 4`, `lines 3-5`.
    pub locator: String,
    /// Human locator in the UI language: `Лист1!B12`, `слайд 3 › «Итоги»`, `стр. 2`.
    pub label: String,
    /// `Бюджет.xlsx, Лист1!B12`.
    pub cite: String,
    pub snippet: String,
    /// UTF-16 `[start, end)` ranges of matched words in `snippet`.
    pub highlights: Vec<[u32; 2]>,
    pub score: f32,
}

/// The hits of one file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchGroup {
    pub path: String,
    pub name: String,
    /// `spreadsheet`, `document`, `presentation`, `pdf`, `text`.
    pub kind: String,
    /// `xlsx`, `docx`, …
    pub format: String,
    /// Workspace projects the file belongs to (ids).
    pub projects: Vec<String>,
    /// Modification time (RFC 3339).
    pub modified: String,
    pub hits: Vec<SearchHit>,
}

/// `GET /v1/search`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchResponse {
    pub query: String,
    /// Files, best first; hits inside a file best first.
    pub groups: Vec<SearchGroup>,
    pub took_ms: u64,
    /// The index is being built: results may be incomplete.
    pub indexing: bool,
}
