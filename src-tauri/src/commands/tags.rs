use tauri::State;

use crate::error::AppError;
use crate::kernel::hub::{LIBRARY_SLUG, WorkspaceHub};
use crate::modules::tags::{self, Tag, TagInput, TagPatch};

/// The tags (D-097); archived ones too when asked.
#[tauri::command]
#[specta::specta]
pub async fn list_tags(hub: State<'_, WorkspaceHub>, archived: bool) -> Result<Vec<Tag>, AppError> {
    Ok(tags::list(&hub.pool(LIBRARY_SLUG)?, archived).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn create_tag(hub: State<'_, WorkspaceHub>, input: TagInput) -> Result<Tag, AppError> {
    Ok(tags::create(&hub.pool(LIBRARY_SLUG)?, input).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn update_tag(hub: State<'_, WorkspaceHub>, id: String, patch: TagPatch) -> Result<Tag, AppError> {
    Ok(tags::update(&hub.pool(LIBRARY_SLUG)?, &id, patch).await?)
}

/// `from`'s meetings and projects become `into`'s; `from` is archived.
#[tauri::command]
#[specta::specta]
pub async fn merge_tags(hub: State<'_, WorkspaceHub>, from: String, into: String) -> Result<Tag, AppError> {
    Ok(tags::merge(&hub.pool(LIBRARY_SLUG)?, &from, &into).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn set_meeting_tag(
    hub: State<'_, WorkspaceHub>,
    meeting_id: String,
    tag_id: Option<String>,
) -> Result<(), AppError> {
    Ok(tags::set_meeting(&hub.pool(LIBRARY_SLUG)?, &meeting_id, tag_id.as_deref()).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn set_project_tag(
    hub: State<'_, WorkspaceHub>,
    project_id: String,
    tag_id: Option<String>,
) -> Result<(), AppError> {
    Ok(tags::set_project(&hub.pool(LIBRARY_SLUG)?, &project_id, tag_id.as_deref()).await?)
}
