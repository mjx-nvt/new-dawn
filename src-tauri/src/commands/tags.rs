use tauri::State;

use crate::error::AppError;
use crate::kernel::hub::Hub;
use crate::modules::tags::{self, Tag, TagInput, TagPatch};

/// The tags (D-097); archived ones too when asked.
#[tauri::command]
#[specta::specta]
pub async fn list_tags(hub: State<'_, Hub>, archived: bool) -> Result<Vec<Tag>, AppError> {
    Ok(tags::list(&hub.pool()?, archived).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn create_tag(hub: State<'_, Hub>, input: TagInput) -> Result<Tag, AppError> {
    Ok(tags::create(&hub.pool()?, input).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn update_tag(hub: State<'_, Hub>, id: String, patch: TagPatch) -> Result<Tag, AppError> {
    Ok(tags::update(&hub.pool()?, &id, patch).await?)
}

/// `from`'s meetings and projects become `into`'s; `from` is archived.
#[tauri::command]
#[specta::specta]
pub async fn merge_tags(hub: State<'_, Hub>, from: String, into: String) -> Result<Tag, AppError> {
    Ok(tags::merge(&hub.pool()?, &from, &into).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn set_meeting_tag(
    hub: State<'_, Hub>,
    meeting_id: String,
    tag_id: Option<String>,
) -> Result<(), AppError> {
    Ok(tags::set_meeting(&hub.pool()?, &meeting_id, tag_id.as_deref()).await?)
}

#[tauri::command]
#[specta::specta]
pub async fn set_project_tag(
    hub: State<'_, Hub>,
    project_id: String,
    tag_id: Option<String>,
) -> Result<(), AppError> {
    Ok(tags::set_project(&hub.pool()?, &project_id, tag_id.as_deref()).await?)
}
