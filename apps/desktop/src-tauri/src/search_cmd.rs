//! Tauri commands of the Search screen (spec: desktop-search).

use lh_proto::files::{IndexStatus, IndexedFile, SearchResponse};
use tauri::State;

use crate::core::{Core, Result};

#[tauri::command]
pub async fn search_query(
    core: State<'_, Core>,
    query: String,
    project: Option<String>,
    kinds: Option<Vec<String>>,
) -> Result<SearchResponse> {
    core.search_query(&query, project, kinds.unwrap_or_default())
        .await
}

#[tauri::command]
pub async fn search_all(
    core: State<'_, Core>,
    query: String,
    limit: Option<usize>,
) -> Result<lh_proto::search::SearchAll> {
    core.search_all(&query, limit).await
}

#[tauri::command]
pub async fn index_status(core: State<'_, Core>) -> Result<IndexStatus> {
    core.index_status().await
}

#[tauri::command]
pub async fn index_add_root(core: State<'_, Core>, path: String) -> Result<IndexStatus> {
    core.index_add_root(&path).await
}

#[tauri::command]
pub async fn index_remove_root(core: State<'_, Core>, path: String) -> Result<IndexStatus> {
    core.index_remove_root(&path).await
}

#[tauri::command]
pub async fn index_rebuild(core: State<'_, Core>) -> Result<IndexStatus> {
    core.index_rebuild().await
}

/// Open (or reveal in Finder) a file the daemon confirms as indexed.
#[tauri::command]
pub async fn search_open(core: State<'_, Core>, path: String, reveal: bool) -> Result<IndexedFile> {
    core.search_open(&path, reveal, lh_platform::open::open_file)
        .await
}
