//! Thread organization calls (spec: thread-organization; change add-chat-organization).

use lh_proto::{Thread, ThreadDeleted, ThreadList, ThreadPatch, ThreadQuery};

use crate::{Daemon, Error};

/// Percent-encode a query value (UTF-8 bytes).
fn enc(v: &str) -> String {
    v.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// `/v1/threads` with the query's filters.
pub fn list_path(q: &ThreadQuery) -> String {
    let mut parts = Vec::new();
    if let Some(p) = q.project.as_deref().filter(|p| !p.trim().is_empty()) {
        parts.push(format!("project={}", enc(p.trim())));
    }
    if q.archived {
        parts.push("archived=true".to_string());
    }
    if q.deleted {
        parts.push("deleted=true".to_string());
    }
    if let Some(s) = q.q.as_deref().filter(|s| !s.trim().is_empty()) {
        parts.push(format!("q={}", enc(s.trim())));
    }
    if parts.is_empty() {
        "/v1/threads".into()
    } else {
        format!("/v1/threads?{}", parts.join("&"))
    }
}

impl Daemon {
    /// `GET /v1/threads` with filters.
    pub async fn query_threads(&self, q: &ThreadQuery) -> Result<Vec<Thread>, Error> {
        Ok(self.get::<ThreadList>(&list_path(q)).await?.threads)
    }

    /// `DELETE /v1/threads/{id}`: soft delete, restorable until `purge_at`.
    pub async fn delete_thread(&self, id: &str) -> Result<ThreadDeleted, Error> {
        self.delete(&format!("/v1/threads/{}", enc(id))).await
    }

    /// `POST /v1/threads/{id}/restore`.
    pub async fn restore_thread(&self, id: &str) -> Result<Thread, Error> {
        self.post(
            &format!("/v1/threads/{}/restore", enc(id)),
            &serde_json::json!({}),
        )
        .await
    }

    /// `PATCH /v1/threads/{id}` with only the organization fields set.
    pub async fn organize_thread(&self, id: &str, patch: &ThreadPatch) -> Result<Thread, Error> {
        self.patch(&format!("/v1/threads/{}", enc(id)), patch).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_path_encodes_filters() {
        assert_eq!(list_path(&ThreadQuery::default()), "/v1/threads");
        let q = ThreadQuery {
            project: Some("none".into()),
            archived: true,
            deleted: false,
            q: Some("смета кухни".into()),
        };
        assert_eq!(
            list_path(&q),
            "/v1/threads?project=none&archived=true&q=%D1%81%D0%BC%D0%B5%D1%82%D0%B0%20%D0%BA%D1%83%D1%85%D0%BD%D0%B8"
        );
    }
}
