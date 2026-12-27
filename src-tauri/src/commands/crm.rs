use tauri::{AppHandle, State};

use crate::error::AppError;
use crate::kernel::hub::Hub;
use crate::modules::crm::{self, Commitment, CommitmentStatus, PersonCard, PersonDossier};
use crate::modules::crm_agent::{self, CrmProposal};

/// The CRM agent's proposals waiting for the owner — all, or those about one record (D-072).
#[tauri::command]
#[specta::specta]
pub async fn list_crm_proposals(hub: State<'_, Hub>, about: Option<String>) -> Result<Vec<CrmProposal>, AppError> {
    Ok(crm_agent::waiting(&hub.pool()?, about.as_deref()).await?)
}

/// Writes a proposal into the CRM, as the agent (once).
#[tauri::command]
#[specta::specta]
pub async fn apply_crm_proposal(hub: State<'_, Hub>, id: String) -> Result<CrmProposal, AppError> {
    Ok(crm_agent::apply(&hub.pool()?, &id).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn dismiss_crm_proposal(hub: State<'_, Hub>, id: String) -> Result<CrmProposal, AppError> {
    Ok(crm_agent::dismiss(&hub.pool()?, &id).await?)
}

/// A meeting's ⋯ → Find CRM proposals: reads its summary now. How many it proposed.
#[tauri::command]
#[specta::specta]
pub async fn find_crm_proposals(app: AppHandle, meeting_id: String) -> Result<u32, AppError> {
    Ok(crm_agent::propose(&app, &meeting_id, true).await?)
}

/// The People page: everyone in the people memory, with last contact and commitments.
#[tauri::command]
#[specta::specta]
pub async fn list_people_cards(
    hub: State<'_, Hub>,
) -> Result<Vec<PersonCard>, AppError> {
    Ok(crm::people(&hub).await?)
}

/// Confirmed commitments of someone the people memory doesn't know (an organisation, a name).
#[tauri::command]
#[specta::specta]
pub async fn list_unlinked_commitments(
    hub: State<'_, Hub>,
) -> Result<Vec<Commitment>, AppError> {
    Ok(crm::unlinked(&hub.pool()?).await?)
}

/// The newest dismissed, for Undo.
#[tauri::command]
#[specta::specta]
pub async fn list_dismissed_commitments(
    hub: State<'_, Hub>,
) -> Result<Vec<Commitment>, AppError> {
    Ok(crm::dismissed(&hub.pool()?).await?)
}

/// Commitments from new summaries, waiting for the owner.
#[tauri::command]
#[specta::specta]
pub async fn list_waiting_commitments(
    hub: State<'_, Hub>,
) -> Result<Vec<Commitment>, AppError> {
    Ok(crm::waiting(&hub.pool()?).await?)
}

/// A person's page: meetings, commitments, notes.
#[tauri::command]
#[specta::specta]
pub async fn get_person(
    hub: State<'_, Hub>,
    id: String,
) -> Result<PersonDossier, AppError> {
    Ok(crm::dossier(&hub.pool()?, &id).await?)
}

/// Confirm, kept, dropped or dismissed.
#[tauri::command]
#[specta::specta]
pub async fn set_commitment_status(
    hub: State<'_, Hub>,
    id: String,
    status: CommitmentStatus,
) -> Result<Commitment, AppError> {
    Ok(crm::set_status(&hub.pool()?, &id, status).await?)
}

/// "Look through earlier meetings": their others' action items become commitments to confirm.
#[tauri::command]
#[specta::specta]
pub async fn collect_commitments(
    hub: State<'_, Hub>,
) -> Result<u32, AppError> {
    Ok(crm::collect(&hub).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn set_person_notes(
    hub: State<'_, Hub>,
    id: String,
    notes: String,
) -> Result<(), AppError> {
    Ok(crm::set_notes(&hub.pool()?, &id, &notes).await?)
}
