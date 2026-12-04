//! «Люди» screen commands (spec: desktop-people; daemon API `/v1/people*`, change
//! add-people-v0): the list, person pages, aliases, merge and split, notes, interactions and
//! capture proposals.

use std::time::Duration;

use lh_proto::MemoryFact;
use lh_proto::people::{
    AcceptProposal, AliasChange, CaptureRequest, DayMeetings, InteractionView, MergeRequest,
    NewInteraction, NewPerson, PeopleList, PeopleProposal, PersonDeleted, PersonDetail, PersonNote,
    PersonPatch, ProposalAccepted, ProposalList,
};

use super::{CmdError, Core, Result};

/// A capture asks a model to read the phrase.
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(120);

fn seg(s: &str) -> String {
    lh_client::encode(s)
}

/// `/v1/people?kind=&q=` (`kind` defaults to `all`, an empty `q` is left out).
pub fn people_list_path(kind: Option<&str>, q: Option<&str>) -> String {
    let kind = kind.filter(|k| !k.trim().is_empty()).unwrap_or("all");
    let mut url = format!("/v1/people?kind={}", seg(kind));
    if let Some(q) = q.map(str::trim).filter(|q| !q.is_empty()) {
        url.push_str(&format!("&q={}", seg(q)));
    }
    url
}

impl Core {
    pub async fn people_list(&self, kind: Option<String>, q: Option<String>) -> Result<PeopleList> {
        Ok(self
            .daemon()
            .get(&people_list_path(kind.as_deref(), q.as_deref()))
            .await?)
    }

    pub async fn person_create(&self, req: &NewPerson) -> Result<PersonDetail> {
        if req.name.trim().is_empty() {
            return Err(CmdError::new("invalid_request", "empty name"));
        }
        Ok(self.daemon().post("/v1/people", req).await?)
    }

    /// A person by id or name (`ambiguous` when a name matches several).
    pub async fn person_get(&self, id: &str) -> Result<PersonDetail> {
        Ok(self
            .daemon()
            .get(&format!("/v1/people/{}", seg(id)))
            .await?)
    }

    pub async fn person_update(&self, id: &str, patch: &PersonPatch) -> Result<PersonDetail> {
        Ok(self
            .daemon()
            .patch(&format!("/v1/people/{}", seg(id)), patch)
            .await?)
    }

    pub async fn person_aliases(&self, id: &str, change: &AliasChange) -> Result<PersonDetail> {
        Ok(self
            .daemon()
            .post(&format!("/v1/people/{}/aliases", seg(id)), change)
            .await?)
    }

    /// Merge `from` (id or name) into `id`.
    pub async fn person_merge(&self, id: &str, from: &str) -> Result<PersonDetail> {
        let req = MergeRequest { from: from.into() };
        Ok(self
            .daemon()
            .post(&format!("/v1/people/{}/merge", seg(id)), &req)
            .await?)
    }

    /// Undo the merge of `id` (a merged entity): the split-off entity.
    pub async fn person_split(&self, id: &str) -> Result<PersonDetail> {
        Ok(self
            .daemon()
            .post(
                &format!("/v1/people/{}/split", seg(id)),
                &serde_json::json!({}),
            )
            .await?)
    }

    /// The meetings of `date` (default today) with known persons (change today-meeting-prep).
    pub async fn people_meetings(&self, date: Option<&str>) -> Result<DayMeetings> {
        let q = date
            .map(|d| format!("?date={}", seg(d)))
            .unwrap_or_default();
        Ok(self
            .daemon()
            .get(&format!("/v1/people/meetings{q}"))
            .await?)
    }

    /// «Удалить» (change people-delete): the person leaves people and memory; restorable for
    /// a week unless `now`.
    pub async fn person_delete(&self, id: &str, now: bool) -> Result<PersonDeleted> {
        let q = if now { "?now=true" } else { "" };
        Ok(self
            .daemon()
            .delete(&format!("/v1/people/{}{q}", seg(id)))
            .await?)
    }

    /// «Отменить» after a delete.
    pub async fn person_restore(&self, id: &str) -> Result<PersonDetail> {
        Ok(self
            .daemon()
            .post(
                &format!("/v1/people/{}/restore", seg(id)),
                &serde_json::json!({}),
            )
            .await?)
    }

    /// «Добавить заметку»: a fact about the person (private unless `private: false`).
    pub async fn person_note(&self, id: &str, note: &PersonNote) -> Result<MemoryFact> {
        if note.text.trim().is_empty() {
            return Err(CmdError::new("invalid_request", "empty note"));
        }
        Ok(self
            .daemon()
            .post(&format!("/v1/people/{}/notes", seg(id)), note)
            .await?)
    }

    pub async fn interaction_add(&self, req: &NewInteraction) -> Result<InteractionView> {
        Ok(self.daemon().post("/v1/people/interactions", req).await?)
    }

    pub async fn interaction_delete(&self, id: &str) -> Result<serde_json::Value> {
        Ok(self
            .daemon()
            .delete(&format!("/v1/people/interactions/{}", seg(id)))
            .await?)
    }

    /// «Записать встречу»: a proposal that changes nothing until accepted.
    pub async fn people_capture(&self, text: &str) -> Result<PeopleProposal> {
        if text.trim().is_empty() {
            return Err(CmdError::new("invalid_request", "empty text"));
        }
        let req = CaptureRequest {
            text: text.into(),
            source: None,
        };
        Ok(self
            .daemon()
            .post_with_timeout("/v1/people/capture", &req, CAPTURE_TIMEOUT)
            .await?)
    }

    pub async fn people_proposals(&self) -> Result<ProposalList> {
        Ok(self.daemon().get("/v1/people/proposals").await?)
    }

    pub async fn people_proposal_accept(
        &self,
        id: &str,
        req: &AcceptProposal,
    ) -> Result<ProposalAccepted> {
        Ok(self
            .daemon()
            .post(&format!("/v1/people/proposals/{}/accept", seg(id)), req)
            .await?)
    }

    pub async fn people_proposal_reject(&self, id: &str) -> Result<serde_json::Value> {
        Ok(self
            .daemon()
            .post(
                &format!("/v1/people/proposals/{}/reject", seg(id)),
                &serde_json::json!({}),
            )
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_path_encodes_the_query() {
        assert_eq!(people_list_path(None, None), "/v1/people?kind=all");
        assert_eq!(
            people_list_path(Some("person"), Some(" Иван ")),
            "/v1/people?kind=person&q=%D0%98%D0%B2%D0%B0%D0%BD"
        );
        assert_eq!(
            people_list_path(Some(""), Some("  ")),
            "/v1/people?kind=all"
        );
    }
}
