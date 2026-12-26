use tauri::State;

use crate::error::AppError;
use crate::kernel::ai::whisper::Language;
use crate::kernel::hub::{WorkspaceHub, LIBRARY_SLUG};
use crate::modules::meetings::types::{self, MeetingTypeView};

/// The meeting types, the default first (a first one is made if there are none).
#[tauri::command]
#[specta::specta]
pub async fn list_meeting_type_templates(hub: State<'_, WorkspaceHub>) -> Result<Vec<MeetingTypeView>, AppError> {
    Ok(types::list(&hub.pool(LIBRARY_SLUG)?).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn create_meeting_type(hub: State<'_, WorkspaceHub>, name: String, language: Language) -> Result<Vec<MeetingTypeView>, AppError> {
    Ok(types::create(&hub.pool(LIBRARY_SLUG)?, &name, language).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn update_meeting_type(hub: State<'_, WorkspaceHub>, id: String, name: String, language: Language) -> Result<Vec<MeetingTypeView>, AppError> {
    Ok(types::update(&hub.pool(LIBRARY_SLUG)?, &id, &name, language).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn set_default_meeting_type(hub: State<'_, WorkspaceHub>, id: String) -> Result<Vec<MeetingTypeView>, AppError> {
    Ok(types::set_default(&hub.pool(LIBRARY_SLUG)?, &id).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn delete_meeting_type(hub: State<'_, WorkspaceHub>, id: String) -> Result<Vec<MeetingTypeView>, AppError> {
    Ok(types::delete(&hub.pool(LIBRARY_SLUG)?, &id).await?)
}
