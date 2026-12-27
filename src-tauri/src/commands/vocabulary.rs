use tauri::State;

use crate::error::AppError;
use crate::kernel::hub::Hub;
use crate::modules::meetings::review;
use crate::modules::vocabulary::{self, Term, TermInput};

#[tauri::command]
#[specta::specta]
pub async fn list_vocabulary(
    hub: State<'_, Hub>,
) -> Result<Vec<Term>, AppError> {
    Ok(vocabulary::list(&hub.pool()?).await?)
}

/// Adds (no id) or updates a term by hand.
#[tauri::command]
#[specta::specta]
pub async fn save_vocabulary_term(
    hub: State<'_, Hub>,
    term: TermInput,
) -> Result<Term, AppError> {
    Ok(vocabulary::save(&hub.pool()?, term).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn delete_vocabulary_term(
    hub: State<'_, Hub>,
    id: String,
) -> Result<(), AppError> {
    Ok(vocabulary::delete(&hub.pool()?, &id).await?)
}

/// What Whisper is told before the next transcription (the title is a placeholder).
#[tauri::command]
#[specta::specta]
pub async fn whisper_prompt_preview(
    hub: State<'_, Hub>,
) -> Result<String, AppError> {
    Ok(vocabulary::preview(&hub).await?)
}

/// Undoes the vocabulary's correction of one transcript line.
#[tauri::command]
#[specta::specta]
pub async fn restore_transcript_segment(
    hub: State<'_, Hub>,
    meeting_id: String,
    seq: u32,
) -> Result<(), AppError> {
    Ok(review::restore_segment(&hub.pool()?, &meeting_id, seq).await?)
}
