//! Who spoke (D-093): a meeting's voices, naming them, and the voices People remembers.

use tauri::{AppHandle, State};

use crate::error::AppError;
use crate::kernel::hub::Hub;
use crate::modules::meetings::speakers::{self, MeetingSpeakers, VoiceMemory, Who};

#[tauri::command]
#[specta::specta]
pub async fn list_meeting_speakers(
    hub: State<'_, Hub>,
    meeting_id: String,
) -> Result<MeetingSpeakers, AppError> {
    Ok(speakers::list(&hub.pool()?, &meeting_id).await?)
}

/// Finds who spoke in a meeting that has a transcript; returns when done (about 20 s for an hour).
/// `speakers`: how many people spoke, when the owner says (2–10).
#[tauri::command]
#[specta::specta]
pub async fn find_meeting_speakers(
    app: AppHandle,
    meeting_id: String,
    speakers: Option<u32>,
) -> Result<MeetingSpeakers, AppError> {
    if speakers.is_some_and(|n| !(2..=10).contains(&n)) {
        return Err(AppError::invalid("Between 2 and 10 people"));
    }
    Ok(speakers::find(&app, &meeting_id, speakers).await?)
}

/// Several voices are one person: they join `keep`.
#[tauri::command]
#[specta::specta]
pub async fn merge_meeting_speakers(
    app: AppHandle,
    meeting_id: String,
    keep: String,
    others: Vec<String>,
) -> Result<MeetingSpeakers, AppError> {
    Ok(speakers::merge(&app, &meeting_id, &keep, &others).await?)
}

/// A line said by someone with no voice in the meeting yet: a new voice from that line.
#[tauri::command]
#[specta::specta]
pub async fn new_line_speaker(
    app: AppHandle,
    meeting_id: String,
    seq: u32,
) -> Result<MeetingSpeakers, AppError> {
    Ok(speakers::new_for_line(&app, &meeting_id, seq).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn name_meeting_speaker(
    app: AppHandle,
    meeting_id: String,
    speaker_id: String,
    who: Who,
) -> Result<MeetingSpeakers, AppError> {
    Ok(speakers::name(&app, &meeting_id, &speaker_id, who).await?)
}

/// One line said by another of the meeting's voices (None: no one known).
#[tauri::command]
#[specta::specta]
pub async fn set_line_speaker(
    hub: State<'_, Hub>,
    meeting_id: String,
    seq: u32,
    speaker_id: Option<String>,
) -> Result<(), AppError> {
    Ok(speakers::set_line(&hub.pool()?, &meeting_id, seq, speaker_id.as_deref()).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn list_voice_memory(
    hub: State<'_, Hub>,
) -> Result<Vec<VoiceMemory>, AppError> {
    Ok(speakers::memory(&hub.pool()?).await?)
}

/// Forgets a person's voice (None = the owner's).
#[tauri::command]
#[specta::specta]
pub async fn forget_voice(
    hub: State<'_, Hub>,
    person_id: Option<String>,
) -> Result<(), AppError> {
    Ok(speakers::forget(&hub.pool()?, person_id.as_deref()).await?)
}
