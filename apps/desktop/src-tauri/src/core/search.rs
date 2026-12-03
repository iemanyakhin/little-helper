//! Search screen commands (spec: desktop-search; daemon API `/v1/search`, `/v1/index`).
//! Opening a file is allowlisted: only paths the daemon confirms as indexed files are opened
//! or revealed, so the page cannot make the app open arbitrary paths.

use std::path::Path;

use lh_proto::files::{IndexRootRequest, IndexStatus, IndexedFile, SearchResponse};

use super::{CmdError, Core, Result};

/// Percent-encode a query value.
fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

impl Core {
    /// Unified search (change unified-command-search): people, facts, conversations, tasks,
    /// outcomes, goals, projects and documents at once.
    pub async fn search_all(
        &self,
        query: &str,
        limit: Option<usize>,
    ) -> Result<lh_proto::search::SearchAll> {
        let q = query.trim();
        if q.is_empty() {
            return Err(CmdError::new("invalid_request", "empty query"));
        }
        let mut url = format!("/v1/search/all?q={}", enc(q));
        if let Some(n) = limit {
            url.push_str(&format!("&limit={n}"));
        }
        Ok(self.daemon().get(&url).await?)
    }

    /// Search indexed documents; `project` is a workspace id or name, `kinds` filter types.
    pub async fn search_query(
        &self,
        query: &str,
        project: Option<String>,
        kinds: Vec<String>,
    ) -> Result<SearchResponse> {
        let q = query.trim();
        if q.is_empty() {
            return Err(CmdError::new("invalid_request", "empty query"));
        }
        let mut url = format!("/v1/search?q={}&limit=50", enc(q));
        if let Some(p) = project.filter(|p| !p.trim().is_empty()) {
            url.push_str(&format!("&project={}", enc(&p)));
        }
        let kinds: Vec<String> = kinds.into_iter().filter(|k| !k.is_empty()).collect();
        if !kinds.is_empty() {
            url.push_str(&format!("&kind={}", enc(&kinds.join(","))));
        }
        Ok(self.daemon().get(&url).await?)
    }

    pub async fn index_status(&self) -> Result<IndexStatus> {
        Ok(self.daemon().get("/v1/index").await?)
    }

    pub async fn index_add_root(&self, path: &str) -> Result<IndexStatus> {
        Ok(self
            .daemon()
            .post(
                "/v1/index/roots",
                &IndexRootRequest {
                    path: path.to_string(),
                },
            )
            .await?)
    }

    pub async fn index_remove_root(&self, path: &str) -> Result<IndexStatus> {
        Ok(self
            .daemon()
            .delete(&format!("/v1/index/roots?path={}", enc(path)))
            .await?)
    }

    pub async fn index_rebuild(&self) -> Result<IndexStatus> {
        Ok(self
            .daemon()
            .post("/v1/index/rebuild", &serde_json::json!({}))
            .await?)
    }

    /// Open an indexed file in its app (`reveal`: show it in Finder). The daemon must confirm
    /// the exact path is an indexed file; `run` starts the program
    /// (`lh_platform::open::open_file` in the app, a recorder in tests).
    pub async fn search_open(
        &self,
        path: &str,
        reveal: bool,
        run: impl FnOnce(&Path, bool) -> std::io::Result<()>,
    ) -> Result<IndexedFile> {
        let p = Path::new(path);
        if !p.is_absolute() || path.split('/').any(|s| s == "..") {
            return Err(CmdError::new(
                "invalid_request",
                "not an absolute file path",
            ));
        }
        let f: IndexedFile = self
            .daemon()
            .get(&format!("/v1/index/file?path={}", enc(path)))
            .await?;
        if !Path::new(&f.path).is_file() {
            return Err(CmdError::new(
                "missing",
                format!("{} no longer exists", f.path),
            ));
        }
        run(Path::new(&f.path), reveal)
            .map_err(|e| CmdError::new("failed", format!("cannot open {}: {e}", f.path)))?;
        Ok(f)
    }
}
