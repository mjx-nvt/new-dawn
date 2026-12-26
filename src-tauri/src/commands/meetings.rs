use std::path::PathBuf;

use tauri::{AppHandle, State};

use crate::error::AppError;
use crate::kernel::ai::whisper::Language;
use crate::kernel::hub::{WorkspaceHub, LIBRARY_SLUG};
use crate::modules::meetings::review;
use crate::modules::meetings::summarise::SummaryJobs;
use crate::modules::meetings::transcribe::{self, ImportRequest, TranscriptionJobs};
use crate::modules::meetings::{
    self, Meeting, MeetingFormat, MeetingHit, MeetingTypeSummary, TranscriptSegment,
};

#[tauri::command]
#[specta::specta]
pub async fn list_meetings(
    hub: State<'_, WorkspaceHub>,
) -> Result<Vec<Meeting>, AppError> {
    Ok(meetings::list(&hub.pool(LIBRARY_SLUG)?).await?)
}

/// Title, transcript and summary search in one workspace (FTS5).
#[tauri::command]
#[specta::specta]
pub async fn search_meetings(
    hub: State<'_, WorkspaceHub>,
    query: String,
) -> Result<Vec<MeetingHit>, AppError> {
    Ok(meetings::search(&hub.pool(LIBRARY_SLUG)?, &query).await?)
}

/// Search by meaning (D-053): the meetings closest to `query`, whatever words they used.
#[tauri::command]
#[specta::specta]
pub async fn search_by_meaning(
    hub: State<'_, WorkspaceHub>,
    query: String,
) -> Result<crate::modules::memory::MeaningSearch, AppError> {
    Ok(crate::modules::memory::search(&hub.pool(LIBRARY_SLUG)?, &query).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn list_meeting_types(
    hub: State<'_, WorkspaceHub>,
) -> Result<Vec<MeetingTypeSummary>, AppError> {
    Ok(crate::modules::meetings::types::summaries(&hub.pool(LIBRARY_SLUG)?).await?)
}

/// Changes (or clears) a meeting's type.
#[tauri::command]
#[specta::specta]
pub async fn set_meeting_type(
    hub: State<'_, WorkspaceHub>,
    meeting_id: String,
    type_id: Option<String>,
) -> Result<Meeting, AppError> {
    Ok(meetings::set_type(&hub.pool(LIBRARY_SLUG)?, &meeting_id, type_id.as_deref()).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn get_meeting(
    hub: State<'_, WorkspaceHub>,
    id: String,
) -> Result<Meeting, AppError> {
    Ok(meetings::get(&hub.pool(LIBRARY_SLUG)?, &id).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn get_transcript(
    hub: State<'_, WorkspaceHub>,
    meeting_id: String,
) -> Result<Vec<TranscriptSegment>, AppError> {
    Ok(meetings::transcript(&hub.pool(LIBRARY_SLUG)?, &meeting_id).await?)
}

/// The recording's peaks for the player (cached beside the recording after the first call).
#[tauri::command]
#[specta::specta]
pub async fn get_waveform(
    hub: State<'_, WorkspaceHub>,
    meeting_id: String,
) -> Result<meetings::waveform::Waveform, AppError> {
    Ok(meetings::waveform::get(&hub.pool(LIBRARY_SLUG)?, &meeting_id).await?)
}

/// Copies the audio into the workspace, creates the meeting and starts transcription.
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
    tag_id: Option<String>,
) -> Result<Meeting, AppError> {
    let request = ImportRequest {
        slug: LIBRARY_SLUG.to_owned(),
        source: PathBuf::from(path),
        title,
        language,
        meeting_type_id,
        presenter,
        presentation,
        tag_id,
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
    Ok(transcribe::start(&app, LIBRARY_SLUG, &meeting_id).await?)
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
    hub: State<'_, WorkspaceHub>,
    meeting_id: String,
    seq: u32,
    text: String,
) -> Result<(), AppError> {
    Ok(review::update_segment(&hub.pool(LIBRARY_SLUG)?, &meeting_id, seq, &text).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn set_meeting_notes(
    hub: State<'_, WorkspaceHub>,
    meeting_id: String,
    notes: String,
) -> Result<Meeting, AppError> {
    Ok(review::set_notes(&hub.pool(LIBRARY_SLUG)?, &meeting_id, &notes).await?)
}

/// A discussion, or a presentation by `presenter` (D-038). Used by the next transcription and summary.
#[tauri::command]
#[specta::specta]
pub async fn set_meeting_format(
    hub: State<'_, WorkspaceHub>,
    meeting_id: String,
    format: MeetingFormat,
    presenter: Option<String>,
) -> Result<Meeting, AppError> {
    Ok(meetings::set_format(&hub.pool(LIBRARY_SLUG)?, &meeting_id, format, presenter.as_deref()).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn rename_meeting(
    hub: State<'_, WorkspaceHub>,
    meeting_id: String,
    title: String,
) -> Result<Meeting, AppError> {
    Ok(review::rename(&hub, LIBRARY_SLUG, &meeting_id, &title).await?)
}

/// Recording to the Trash; transcript, summary and export rows deleted (exported files stay).
#[tauri::command]
#[specta::specta]
pub async fn delete_meeting(
    hub: State<'_, WorkspaceHub>,
    transcriptions: State<'_, TranscriptionJobs>,
    summaries: State<'_, SummaryJobs>,
    meeting_id: String,
) -> Result<(), AppError> {
    let running = transcriptions.contains(&meeting_id)
        || summaries.contains(&meeting_id)
        || meetings::speakers::running(&meeting_id);
    Ok(review::delete_meeting(&hub, LIBRARY_SLUG, &meeting_id, running).await?)
}
