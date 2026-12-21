//! Who spoke (D-093): a meeting's voices, naming them, and the voices People remembers.

use tauri::{AppHandle, State};

use crate::error::AppError;
use crate::kernel::hub::WorkspaceHub;
use crate::modules::meetings::speakers::{self, MeetingSpeakers, VoiceMemory, Who};

#[tauri::command]
#[specta::specta]
pub async fn list_meeting_speakers(
    app: AppHandle,
    hub: State<'_, WorkspaceHub>,
    slug: String,
    meeting_id: String,
) -> Result<MeetingSpeakers, AppError> {
    Ok(speakers::list(&app, &hub.pool(&slug)?, &meeting_id).await?)
}

/// Finds who spoke in a meeting that has a transcript; returns when done (minutes for an hour).
#[tauri::command]
#[specta::specta]
pub async fn find_meeting_speakers(
    app: AppHandle,
    slug: String,
    meeting_id: String,
) -> Result<MeetingSpeakers, AppError> {
    Ok(speakers::find(&app, &slug, &meeting_id).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn name_meeting_speaker(
    app: AppHandle,
    slug: String,
    meeting_id: String,
    speaker_id: String,
    who: Who,
) -> Result<MeetingSpeakers, AppError> {
    Ok(speakers::name(&app, &slug, &meeting_id, &speaker_id, who).await?)
}

/// One line said by another of the meeting's voices (None: no one known).
#[tauri::command]
#[specta::specta]
pub async fn set_line_speaker(
    hub: State<'_, WorkspaceHub>,
    slug: String,
    meeting_id: String,
    seq: u32,
    speaker_id: Option<String>,
) -> Result<(), AppError> {
    Ok(speakers::set_line(&hub.pool(&slug)?, &meeting_id, seq, speaker_id.as_deref()).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn list_voice_memory(
    hub: State<'_, WorkspaceHub>,
    slug: String,
) -> Result<Vec<VoiceMemory>, AppError> {
    Ok(speakers::memory(&hub.pool(&slug)?).await?)
}

/// Forgets a person's voice (None = the owner's).
#[tauri::command]
#[specta::specta]
pub async fn forget_voice(
    hub: State<'_, WorkspaceHub>,
    slug: String,
    person_id: Option<String>,
) -> Result<(), AppError> {
    Ok(speakers::forget(&hub.pool(&slug)?, person_id.as_deref()).await?)
}
