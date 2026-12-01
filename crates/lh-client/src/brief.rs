//! Daily brief and scheduler calls (spec: daily-brief, "Brief API").

use std::time::Duration;

use lh_proto::brief::{Brief, BriefList, JobList, NewBrief};

use crate::{Daemon, Error};

/// Building a brief may wait for the model (at most 60 s in the daemon).
const BUILD_TIMEOUT: Duration = Duration::from_secs(90);

impl Daemon {
    /// `POST /v1/briefs`: build a brief now (for `date`, default today).
    pub async fn create_brief(&self, date: Option<&str>) -> Result<Brief, Error> {
        let req = NewBrief {
            date: date.map(str::to_string),
        };
        self.post_with_timeout("/v1/briefs", &req, BUILD_TIMEOUT)
            .await
    }

    /// `GET /v1/briefs[?date=]`: newest first.
    pub async fn briefs(
        &self,
        date: Option<&str>,
        limit: Option<usize>,
    ) -> Result<BriefList, Error> {
        let mut q = Vec::new();
        if let Some(d) = date {
            q.push(format!("date={}", crate::encode(d)));
        }
        if let Some(l) = limit {
            q.push(format!("limit={l}"));
        }
        let path = if q.is_empty() {
            "/v1/briefs".to_string()
        } else {
            format!("/v1/briefs?{}", q.join("&"))
        };
        self.get(&path).await
    }

    /// `GET /v1/briefs/today`.
    pub async fn brief_today(&self) -> Result<Brief, Error> {
        self.get("/v1/briefs/today").await
    }

    /// `GET /v1/scheduler/jobs`.
    pub async fn scheduler_jobs(&self) -> Result<JobList, Error> {
        self.get("/v1/scheduler/jobs").await
    }
}
