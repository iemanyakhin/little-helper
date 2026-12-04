//! Tauri commands of the «Люди» screen (spec: desktop-people, change add-people-v0).

use lh_proto::MemoryFact;
use lh_proto::people::{
    AcceptProposal, AliasChange, InteractionView, NewInteraction, NewPerson, PeopleList,
    PeopleProposal, PersonDetail, PersonNote, PersonPatch, ProposalAccepted, ProposalList,
};
use tauri::State;

use crate::core::{Core, Result};

#[tauri::command]
pub async fn people_list(
    core: State<'_, Core>,
    kind: Option<String>,
    q: Option<String>,
) -> Result<PeopleList> {
    core.people_list(kind, q).await
}

#[tauri::command]
pub async fn person_create(core: State<'_, Core>, request: NewPerson) -> Result<PersonDetail> {
    core.person_create(&request).await
}

#[tauri::command]
pub async fn person_get(core: State<'_, Core>, id: String) -> Result<PersonDetail> {
    core.person_get(&id).await
}

#[tauri::command]
pub async fn person_update(
    core: State<'_, Core>,
    id: String,
    patch: PersonPatch,
) -> Result<PersonDetail> {
    core.person_update(&id, &patch).await
}

#[tauri::command]
pub async fn person_aliases(
    core: State<'_, Core>,
    id: String,
    change: AliasChange,
) -> Result<PersonDetail> {
    core.person_aliases(&id, &change).await
}

#[tauri::command]
pub async fn person_merge(core: State<'_, Core>, id: String, from: String) -> Result<PersonDetail> {
    core.person_merge(&id, &from).await
}

#[tauri::command]
pub async fn person_split(core: State<'_, Core>, id: String) -> Result<PersonDetail> {
    core.person_split(&id).await
}

#[tauri::command]
pub async fn people_meetings(
    core: State<'_, Core>,
    date: Option<String>,
) -> Result<lh_proto::people::DayMeetings> {
    core.people_meetings(date.as_deref()).await
}

#[tauri::command]
pub async fn person_delete(
    core: State<'_, Core>,
    id: String,
    now: Option<bool>,
) -> Result<lh_proto::people::PersonDeleted> {
    core.person_delete(&id, now.unwrap_or(false)).await
}

#[tauri::command]
pub async fn person_restore(core: State<'_, Core>, id: String) -> Result<PersonDetail> {
    core.person_restore(&id).await
}

#[tauri::command]
pub async fn person_note(
    core: State<'_, Core>,
    id: String,
    note: PersonNote,
) -> Result<MemoryFact> {
    core.person_note(&id, &note).await
}

#[tauri::command]
pub async fn interaction_add(
    core: State<'_, Core>,
    request: NewInteraction,
) -> Result<InteractionView> {
    core.interaction_add(&request).await
}

#[tauri::command]
pub async fn interaction_delete(core: State<'_, Core>, id: String) -> Result<serde_json::Value> {
    core.interaction_delete(&id).await
}

#[tauri::command]
pub async fn people_capture(core: State<'_, Core>, text: String) -> Result<PeopleProposal> {
    core.people_capture(&text).await
}

#[tauri::command]
pub async fn people_proposals(core: State<'_, Core>) -> Result<ProposalList> {
    core.people_proposals().await
}

#[tauri::command]
pub async fn people_proposal_accept(
    core: State<'_, Core>,
    id: String,
    request: AcceptProposal,
) -> Result<ProposalAccepted> {
    core.people_proposal_accept(&id, &request).await
}

#[tauri::command]
pub async fn people_proposal_reject(
    core: State<'_, Core>,
    id: String,
) -> Result<serde_json::Value> {
    core.people_proposal_reject(&id).await
}
