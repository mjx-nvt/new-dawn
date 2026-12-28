use std::path::PathBuf;

use tauri::{AppHandle, State};

use crate::error::AppError;
use crate::kernel::ai::whisper::Language;
use crate::kernel::hub::Hub;
use crate::modules::meetings::review;
use crate::modules::meetings::summarise::SummaryJobs;
use crate::modules::meetings::transcribe::{self, ImportRequest, TranscriptionJobs};
use crate::modules::meetings::{
    self, Meeting, MeetingFormat, MeetingHit, MeetingTypeSummary, TranscriptSegment,
};

#[tauri::command]
#[specta::specta]
pub async fn list_meetings(
    hub: State<'_, Hub>,
) -> Result<Vec<Meeting>, AppError> {
    Ok(meetings::list(&hub.pool()?).await?)
}

/// Title, transcript and summary search in the library (FTS5).
#[tauri::command]
#[specta::specta]
pub async fn search_meetings(
    hub: State<'_, Hub>,
    query: String,
) -> Result<Vec<MeetingHit>, AppError> {
    Ok(meetings::search(&hub.pool()?, &query).await?)
}

/// Search by meaning (D-053): the meetings closest to `query`, whatever words they used.
#[tauri::command]
#[specta::specta]
pub async fn search_by_meaning(
    hub: State<'_, Hub>,
    query: String,
) -> Result<crate::modules::memory::MeaningSearch, AppError> {
    Ok(crate::modules::memory::search(&hub.pool()?, &query).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn list_meeting_types(
    hub: State<'_, Hub>,
) -> Result<Vec<MeetingTypeSummary>, AppError> {
    Ok(crate::modules::meetings::types::summaries(&hub.pool()?).await?)
}

/// Changes (or clears) a meeting's type.
#[tauri::command]
#[specta::specta]
pub async fn set_meeting_type(
    hub: State<'_, Hub>,
    meeting_id: String,
    type_id: Option<String>,
) -> Result<Meeting, AppError> {
    Ok(meetings::set_type(&hub.pool()?, &meeting_id, type_id.as_deref()).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn get_meeting(
    hub: State<'_, Hub>,
    id: String,
) -> Result<Meeting, AppError> {
    Ok(meetings::get(&hub.pool()?, &id).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn get_transcript(
    hub: State<'_, Hub>,
    meeting_id: String,
) -> Result<Vec<TranscriptSegment>, AppError> {
    Ok(meetings::transcript(&hub.pool()?, &meeting_id).await?)
}

/// The recording's peaks for the player (cached beside the recording after the first call).
#[tauri::command]
#[specta::specta]
pub async fn get_waveform(
    hub: State<'_, Hub>,
    meeting_id: String,
) -> Result<meetings::waveform::Waveform, AppError> {
    Ok(meetings::waveform::get(&hub.pool()?, &meeting_id).await?)
}

/// Copies the audio into the library, creates the meeting and starts transcription.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)] // a command's arguments are its IPC fields
pub async fn import_audio(
    app: AppHandle,
    path: String,
    title: String,
    language: Language,
    meeting_type_id: Option<String>,
    presentation: bool,
    presenter: Option<String>,
    entity_id: Option<String>,
) -> Result<Meeting, AppError> {
    let request = ImportRequest {
        source: PathBuf::from(path),
        title,
        language,
        meeting_type_id,
        presenter,
        presentation,
        entity_id,
    };
    Ok(transcribe::import(&app, request).await?)
}

/// Re-runs transcription (after a failure or cancel, or to retry with another model).
#[tauri::command]
#[specta::specta]
pub async fn transcribe_meeting(
    app: AppHandle,
    meeting_id: String,
) -> Result<(), AppError> {
    Ok(transcribe::start(&app, &meeting_id).await?)
}

#[tauri::command]
#[specta::specta]
pub fn cancel_transcription(
    jobs: State<'_, TranscriptionJobs>,
    meeting_id: String,
) -> Result<(), AppError> {
    jobs.cancel(&meeting_id);
    Ok(())
}

/// Corrects one transcript line (the next summary run reads it).
#[tauri::command]
#[specta::specta]
pub async fn update_transcript_segment(
    hub: State<'_, Hub>,
    meeting_id: String,
    seq: u32,
    text: String,
) -> Result<(), AppError> {
    Ok(review::update_segment(&hub.pool()?, &meeting_id, seq, &text).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn set_meeting_notes(
    hub: State<'_, Hub>,
    meeting_id: String,
    notes: String,
) -> Result<Meeting, AppError> {
    Ok(review::set_notes(&hub.pool()?, &meeting_id, &notes).await?)
}

/// Minutes sent (D-110): the owner's tick.
#[tauri::command]
#[specta::specta]
pub async fn set_minutes_sent(hub: State<'_, Hub>, meeting_id: String, sent: bool) -> Result<Meeting, AppError> {
    Ok(meetings::set_minutes_sent(&hub.pool()?, &meeting_id, sent).await?)
}

/// Today's Minutes to send: summarised in the last 30 days, not ticked (D-110).
#[tauri::command]
#[specta::specta]
pub async fn minutes_to_send(hub: State<'_, Hub>) -> Result<Vec<Meeting>, AppError> {
    Ok(meetings::minutes_to_send(&hub.pool()?).await?)
}

/// The meeting's one project, or none (D-110).
#[tauri::command]
#[specta::specta]
pub async fn set_meeting_project(hub: State<'_, Hub>, meeting_id: String, project_id: Option<String>) -> Result<Meeting, AppError> {
    Ok(meetings::set_project(&hub.pool()?, &meeting_id, project_id.as_deref().filter(|p| !p.is_empty())).await?)
}

/// A discussion, or a presentation by `presenter` (D-038). Used by the next transcription and summary.
#[tauri::command]
#[specta::specta]
pub async fn set_meeting_format(
    hub: State<'_, Hub>,
    meeting_id: String,
    format: MeetingFormat,
    presenter: Option<String>,
) -> Result<Meeting, AppError> {
    Ok(meetings::set_format(&hub.pool()?, &meeting_id, format, presenter.as_deref()).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn rename_meeting(
    hub: State<'_, Hub>,
    meeting_id: String,
    title: String,
) -> Result<Meeting, AppError> {
    Ok(review::rename(&hub, &meeting_id, &title).await?)
}

/// Recording to the Trash; transcript, summary and export rows deleted (exported files stay).
#[tauri::command]
#[specta::specta]
pub async fn delete_meeting(
    hub: State<'_, Hub>,
    transcriptions: State<'_, TranscriptionJobs>,
    summaries: State<'_, SummaryJobs>,
    meeting_id: String,
) -> Result<(), AppError> {
    let running = transcriptions.contains(&meeting_id)
        || summaries.contains(&meeting_id)
        || meetings::speakers::running(&meeting_id);
    Ok(review::delete_meeting(&hub, &meeting_id, running).await?)
}
